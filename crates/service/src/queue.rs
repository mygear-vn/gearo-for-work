//! Máy chỉ chạy một câu trả lời mỗi lúc, nên các câu hỏi xếp hàng.
//! Chủ máy luôn được chen lên đầu; thành viên trong nhóm trả lời theo thứ tự tới.

use crate::{Generation, Inner, Service, lock};
use gfw_core::{Error, Result};
use gfw_storage::{Member, ModelRecord, Role, Status};
use std::collections::VecDeque;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

/// Câu hỏi của thành viên đang chờ; nhiều hơn thì từ chối thay vì để chờ rất lâu.
const MAX_WAITING: usize = 12;

#[derive(Clone)]
pub(crate) struct Job {
    pub conversation: String,
    pub message_id: i64,
    model: ModelRecord,
    member: Option<Member>,
}

#[derive(Default)]
pub(crate) struct Queue {
    busy: bool,
    /// Việc đang chạy và cách dừng nó.
    running: Option<(Job, CancellationToken)>,
    waiting: VecDeque<Job>,
}

/// Một câu hỏi đang chờ tới lượt, để giao diện nói rõ.
#[derive(Clone, Debug, PartialEq)]
pub struct Waiting {
    pub conversation: String,
    /// Tên thành viên; `None` là chủ máy.
    pub member: Option<String>,
}

impl Inner {
    fn publish(&self, queue: &Queue) {
        let waiting = queue.waiting.iter().map(|j| Waiting {
            conversation: j.conversation.clone(),
            member: j.member.as_ref().map(|m| m.name.clone()),
        });
        let waiting = waiting.collect();
        self.live(|l| {
            l.waiting = waiting;
            l.revision += 1;
        });
    }

    /// Mỗi người chỉ có một câu đang được trả lời hoặc đang chờ.
    pub(crate) fn has_job(&self, member: Option<&str>) -> bool {
        let q = lock(&self.queue);
        q.running.iter().map(|r| &r.0).chain(&q.waiting).any(|j| j.member.as_ref().map(|m| m.id.as_str()) == member)
    }

    /// Thêm câu trả lời trống vào cuộc trò chuyện rồi xếp hàng.
    pub(crate) fn enqueue(
        self: &Arc<Self>,
        conversation: &str,
        model: ModelRecord,
        member: Option<Member>,
    ) -> Result<()> {
        let mut q = lock(&self.queue);
        if member.is_some() && q.waiting.len() >= MAX_WAITING {
            return Err(Error::QueueFull);
        }
        let message_id =
            self.storage.add_message(conversation, Role::Assistant, "", Status::Streaming, Some(&model.name))?;
        let job = Job { conversation: conversation.into(), message_id, model, member };
        if job.member.is_none() {
            q.waiting.push_front(job);
        } else {
            q.waiting.push_back(job);
        }
        if q.busy {
            self.publish(&q);
            return Ok(());
        }
        q.busy = true;
        let first = self.next(&mut q);
        drop(q);
        if let Some(first) = first {
            let inner = self.clone();
            self.handle.spawn(async move { inner.work(first).await });
        }
        Ok(())
    }

    /// Lấy việc kế tiếp và đánh dấu là đang chạy, cùng trong một lần giữ khóa để lệnh dừng không lọt khe.
    fn next(&self, q: &mut Queue) -> Option<(Job, CancellationToken)> {
        q.running = q.waiting.pop_front().map(|j| (j, CancellationToken::new()));
        q.busy = q.running.is_some();
        if let Some((job, _)) = &q.running {
            self.live(|l| {
                if job.member.is_none() {
                    l.error = None;
                }
                l.generation = Some(Generation {
                    conversation: job.conversation.clone(),
                    message_id: job.message_id,
                    member: job.member.clone(),
                    text: String::new(),
                    thinking: false,
                    dropped: 0,
                    part: None,
                    first_token: None,
                });
            });
        }
        self.publish(q);
        q.running.clone()
    }

    async fn work(self: Arc<Self>, first: (Job, CancellationToken)) {
        let mut next = Some(first);
        while let Some((job, cancel)) = next {
            self.run_generation(&job.conversation, job.message_id, &job.model, cancel).await;
            next = self.next(&mut lock(&self.queue));
        }
    }

    /// Dừng việc đang chạy và bỏ các việc đang chờ hợp với điều kiện.
    pub(crate) fn stop_where(&self, which: impl Fn(&str, Option<&Member>) -> bool) {
        let mut q = lock(&self.queue);
        let hit = |j: &Job| which(&j.conversation, j.member.as_ref());
        if let Some((job, cancel)) = &q.running
            && hit(job)
        {
            cancel.cancel();
        }
        let (gone, kept): (VecDeque<_>, VecDeque<_>) = std::mem::take(&mut q.waiting).into_iter().partition(hit);
        q.waiting = kept;
        for job in &gone {
            let _ = self.storage.update_message(job.message_id, "", Status::Stopped, None);
        }
        if !gone.is_empty() {
            self.publish(&q);
        }
    }

    /// Chủ máy bấm Dừng: chỉ dừng câu của chủ máy.
    pub(crate) fn stop_own(&self) {
        self.stop_where(|_, member| member.is_none());
    }
}

impl Service {
    pub fn stop(&self) {
        self.inner.stop_own();
    }

    pub(crate) fn stop_all(&self) {
        self.inner.stop_where(|_, _| true);
    }
}
