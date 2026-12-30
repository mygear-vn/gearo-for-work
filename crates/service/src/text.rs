//! Câu chữ phụ thuộc dữ liệu, dùng chung cho mọi giao diện để các nền tảng không nói khác nhau.

use crate::{Engine, Isolation};
use gfw_core::{Lang, ram};
use gfw_models::Backend;
use gfw_models::hardware::Hardware;
use gfw_models::select::Fit;
use gfw_storage::Problem;

/// "Apple M1, 16 GB bộ nhớ dùng chung cho CPU và GPU"
pub fn machine(h: &Hardware, lang: Lang) -> String {
    let total = ram(h.ram);
    match &h.gpu {
        Some(g) if h.cpu == g.name => lang.pick(
            format!("{}, {total} bộ nhớ dùng chung cho CPU và GPU", h.cpu),
            format!("{}, {total} memory shared by the CPU and GPU", h.cpu),
        ),
        Some(g) => match g.memory {
            Some(vram) => lang.pick(
                format!("{}, {total} RAM, GPU {} có {} VRAM", h.cpu, g.name, ram(vram)),
                format!("{}, {total} RAM, {} GPU with {} VRAM", h.cpu, g.name, ram(vram)),
            ),
            None => lang.pick(
                format!("{}, GPU {}, {total} bộ nhớ dùng chung", h.cpu, g.name),
                format!("{}, {} GPU, {total} shared memory", h.cpu, g.name),
            ),
        },
        None => lang.pick(
            format!("{}, {total} RAM, không có GPU dùng được", h.cpu),
            format!("{}, {total} RAM, no usable GPU", h.cpu),
        ),
    }
}

pub fn backend_note(b: Backend, lang: Lang) -> &'static str {
    match b {
        Backend::Metal => lang.pick("GPU của Apple", "Apple GPU"),
        Backend::Cuda13 | Backend::Cuda12 => lang.pick("GPU NVIDIA, nhanh nhất", "NVIDIA GPU, fastest"),
        Backend::OpenCl => lang.pick("GPU Adreno", "Adreno GPU"),
        Backend::Vulkan => lang.pick("GPU của mọi hãng, tải nhẹ", "GPUs of any brand, small download"),
        Backend::Cpu => lang.pick("Không dùng GPU, chậm hơn", "Does not use the GPU, slower"),
    }
}

pub fn engine_text(engine: &Engine, memory: u64, lang: Lang) -> String {
    match engine {
        Engine::Stopped => {
            lang.pick("Chưa chạy. Tự bật khi bạn gửi tin.", "Not running. It starts when you send a message.").into()
        }
        Engine::Loading => lang.pick("Đang nạp model…", "Loading the model…").into(),
        Engine::Ready { context, isolation, gpu_layers, .. } => {
            let gpu = match gpu_layers {
                Some((n, all)) if n == all => lang.pick("chạy trên GPU".to_string(), "on the GPU".to_string()),
                Some((0, _)) => {
                    lang.pick("chạy trên CPU, chậm hơn GPU".to_string(), "on the CPU, slower than a GPU".to_string())
                }
                Some((n, all)) => lang.pick(
                    format!("{n}/{all} lớp trên GPU, còn lại trên CPU"),
                    format!("{n}/{all} layers on the GPU, the rest on the CPU"),
                ),
                None => lang.pick("không rõ đang dùng GPU hay CPU".to_string(), "GPU or CPU use unknown".to_string()),
            };
            let guard = match isolation {
                Isolation::Enforced => {
                    lang.pick("mạng bị hệ điều hành chặn", "network blocked by the operating system")
                }
                Isolation::SocketOnly => lang.pick(
                    "không mở cổng mạng, nhưng hệ điều hành chưa chặn mạng",
                    "opens no network port, but the operating system does not block it",
                ),
            };
            lang.pick(
                format!("Đang chạy, {gpu}, ngữ cảnh {context} token, RAM {}, {guard}.", ram(memory)),
                format!("Running, {gpu}, {context}-token context, {} RAM, {guard}.", ram(memory)),
            )
        }
    }
}

pub fn fit_note(fit: Fit, lang: Lang) -> &'static str {
    match fit {
        Fit::Good => "",
        Fit::Slow => lang.pick(
            "Chạy được nhưng chữ sẽ hiện chậm trên máy này.",
            "Works, but answers will be slow on this computer.",
        ),
        Fit::TooBig => {
            lang.pick("Máy không đủ bộ nhớ cho model này.", "This computer does not have enough memory for it.")
        }
    }
}

pub fn problem_text(p: Problem, lang: Lang) -> &'static str {
    match p {
        Problem::Missing => lang.pick("Không còn file này ở chỗ cũ.", "The file is not there."),
        Problem::Exists => lang.pick("Đã có file khác cùng tên ở đó.", "Another file with that name is already there."),
        Problem::Outside => lang.pick("Đã chặn vì nằm ngoài thư mục được giao.", "Blocked: outside the chosen folder."),
        Problem::BadName => lang.pick("Tên file không hợp lệ.", "The file name is not valid."),
        Problem::NotFile => lang.pick("Đây là thư mục, không phải file.", "This is a folder, not a file."),
        Problem::Extension => lang.pick("Đã chặn vì đổi đuôi file.", "Blocked: it would change the file type."),
        Problem::Denied => lang.pick("Hệ điều hành không cho phép.", "The operating system did not allow it."),
        Problem::Disk => lang
            .pick("Không đọc hoặc ghi được đĩa. Có thể ổ đĩa đã đầy.", "The disk could not be used. It may be full."),
        Problem::Unreadable => lang.pick("Không đọc được chữ trong file này.", "No text could be read from this file."),
        Problem::Empty => lang.pick("Model không viết ra nội dung nào.", "The model wrote no content."),
        Problem::Changed => lang.pick(
            "File đã được sửa sau khi tạo nên được giữ lại.",
            "The file was edited after it was created, so it was kept.",
        ),
    }
}
