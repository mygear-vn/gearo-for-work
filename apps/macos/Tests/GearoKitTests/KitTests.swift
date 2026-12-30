import Foundation
import Testing

@testable import GearoKit

private func plain(_ b: [Block]) -> [String] {
    b.map {
        switch $0 {
        case .paragraph(let t): "p:" + String(t.characters)
        case .heading(let l, let t): "h\(l):" + String(t.characters)
        case .item(let d, let m, let t): "i\(d)\(m)" + String(t.characters)
        case .quote(let t): "q:" + String(t.characters)
        case .code(let l, let t): "c\(l ?? ""):" + t
        case .table(let h, let r):
            "t:" + ([h] + r).map { $0.map { String($0.characters) }.joined(separator: "|") }.joined(separator: "/")
        case .rule: "rule"
        }
    }
}

private let sample = """
    # Tiêu đề

    Đoạn **đậm** và `code`.

    1. một

       tiếp
    2. hai
       - con

    ```rust
    let a = 1;

    let b = 2;
    ```

    | A | B |
    |---|---|
    | 1 |  |
    | x<br>y | 2 |

    > trích

    ---

    hết
    """

@Test func markdownBlocks() {
    #expect(
        plain(MarkdownStream(sample).blocks) == [
            "h1:Tiêu đề", "p:Đoạn đậm và code.", "i11.một", "i1tiếp", "i12.hai", "i2•con",
            "crust:let a = 1;\n\nlet b = 2;", "t:A|B/1|/x\ny|2", "q:trích", "rule", "p:hết",
        ])
}

@Test func streamingInAnyPiecesGivesTheSameBlocks() {
    let whole = plain(MarkdownStream(sample).blocks)
    for size in [1, 3, 7, 40] {
        var s = MarkdownStream()
        var rest = Substring(sample)
        while !rest.isEmpty {
            s.append(String(rest.prefix(size)))
            rest = rest.dropFirst(size)
        }
        #expect(plain(s.blocks) == whole, "cắt mỗi \(size) ký tự")
        #expect(!s.settled.isEmpty)
    }
}

@Test func imagesAreNeverKeptAndLinksAreChecked() {
    let blocks = MarkdownStream("![bí mật](https://evil.example/x.png?q=1) và [web](https://mygear.com.vn)").blocks
    guard case .paragraph(let t) = blocks.first else { Issue.record("không có đoạn"); return }
    #expect(t.runs.allSatisfy { $0.imageURL == nil })
    #expect(t.runs.contains { $0.link?.host() == "mygear.com.vn" })
    for bad in ["file:///etc/passwd", "javascript:alert(1)", "smb://h/x", "vscode://x"] {
        #expect(!openable(URL(string: bad)!), "\(bad)")
    }
    #expect(openable(URL(string: "mailto:a@b.vn")!))
}

@Test func commandsMatchTheProtocol() throws {
    func json(_ c: Command) throws -> NSDictionary {
        try #require(JSONSerialization.jsonObject(with: c.line) as? NSDictionary)
    }
    #expect(try json(.send(conversation: nil, text: "a\n\"b\"")) == ["cmd": "send", "arg": ["conversation": NSNull(), "text": "a\n\"b\""]])
    #expect(try json(.change(.offlineLock(true))) == ["cmd": "change", "arg": ["key": "offlineLock", "value": true]])
    #expect(try json(.addRecording(path: "/h.aac", workspace: "w")) == ["cmd": "addRecording", "arg": ["path": "/h.aac", "workspace": "w"]])
    #expect(try json(.useFound("/m.gguf")) == ["cmd": "useFound", "arg": "/m.gguf"])
    #expect(try json(.chooseFolder(nil)) == ["cmd": "chooseFolder", "arg": NSNull()])
    #expect(try json(.decide(message: 7, allow: [0, 2])) == ["cmd": "decide", "arg": ["message": 7, "allow": [0, 2]]])
    #expect(String(decoding: Command.stop.line, as: UTF8.self) == #"{"cmd":"stop"}"#)
}

private func message(_ id: Int64, _ role: Message.Role, _ text: String) -> Message {
    Message(id: id, role: role, content: text, state: .done, model: nil, tokens: nil, tokensPerSec: nil, sources: nil, steps: nil)
}

@MainActor @Test func streamAppendsAndKeepsRows() {
    let s = Store()
    s.apply(.conversation(id: "a", [message(1, .user, "hỏi"), message(2, .assistant, "Tiếng ")]))
    let row = s.messages[1]
    s.apply(.text(message: 2, append: "Việt", thinking: false, dropped: 3))
    #expect(row.content == "Tiếng Việt" && s.dropped == 3)
    s.apply(.conversation(id: "a", [message(1, .user, "hỏi"), message(2, .assistant, "Tiếng Việt")]))
    #expect(s.messages[1] === row)
}

@MainActor @Test func rejectedTextReturnsToTheComposer() {
    let s = Store()
    s.apply(.sendRejected(text: "nháp", error: "lỗi"))
    #expect(s.draft == "nháp" && s.error == "lỗi")
    s.draft = "đang gõ câu mới"
    s.apply(.sendRejected(text: "nháp", error: "lỗi"))
    #expect(s.draft == "đang gõ câu mới")
}

@MainActor @Test func nothingIsSentWithoutAModel() {
    let s = Store()
    var sent: [Command] = []
    s.connect { sent.append($0) }
    s.draft = "chào"
    s.submit()
    #expect(sent.isEmpty && s.draft == "chào")
}

/// Chạy với lõi thật khi có đường dẫn: GEARO_CORE=<gearo-core> swift test
@MainActor @Test(.enabled(if: ProcessInfo.processInfo.environment["GEARO_CORE"] != nil), .timeLimit(.minutes(1)))
func talksToTheRealCore() async throws {
    let dir = FileManager.default.temporaryDirectory.appending(path: "gearo-kit-\(UUID().uuidString)")
    defer { try? FileManager.default.removeItem(at: dir) }
    var env = ProcessInfo.processInfo.environment
    env["GEARO_WORK_DATA"] = dir.path
    let core = try Core(executable: URL(filePath: env["GEARO_CORE"]!), environment: env)
    let s = Store()
    s.connect(core)
    func wait(_ done: () -> Bool) async throws {
        let end = ContinuousClock.now + .seconds(10)
        while !done() {
            try #require(ContinuousClock.now < end, "quá hạn")
            try await Task.sleep(for: .milliseconds(5))
        }
    }
    try await wait { s.loaded && s.status != nil }
    #expect(s.status?.engines.first?.best == true)
    #expect(s.status?.models.contains(where: \.suggested) == true)
    s.send(.change(.lang(.en)))
    try await wait { s.lang == .en }
    #expect(s.status?.engineText.hasPrefix("Not running") == true)
    s.send(.send(conversation: nil, text: "chào"))
    try await wait { s.error != nil }
    #expect(s.draft == "chào")
    s.willClose()
    core.shutdown()
    try await Task.sleep(for: .milliseconds(100))
    #expect(!s.lost)
}

@Test func listItemsSettleWithoutChangingTheResult() {
    let sources = [
        "Mở đầu:\n1. một\n2. hai\n   thụt vào\n3. ba\n\nHết.",
        "1. a\n1. b\n1. c\n",
        "- a\n  - con\n- b\n\n- c\n* d\n",
        "10. mười\n11. mười một\n\n```\n1. mã\n2. mã\n```\n\n12. mười hai\n",
        "- **đậm** và chữ\nliền dòng\n- hai\n",
    ]
    for source in sources {
        var stream = MarkdownStream()
        for c in source { stream.append(String(c)) }
        #expect(stream.blocks == MarkdownStream.parse(source), "\(source)")
    }
    let long = MarkdownStream((1...40).map { "\($0). mục" }.joined(separator: "\n"))
    #expect(long.settled.count == 39)
}

@MainActor @Test func documentsAndWorkspacesReachTheStore() throws {
    func event(_ json: String) throws -> Event { try JSONDecoder().decode(Event.self, from: Data(json.utf8)) }
    let s = Store()
    var sent: [Command] = []
    s.connect { sent.append($0) }
    s.apply(try event(#"{"type":"settings","lang":"vi","theme":"dark","uiScale":100,"offlineLock":false,"contextTokens":8192,"thinking":false,"activeModel":null,"workspace":"w2","useDocuments":true,"status":null}"#))
    #expect(!s.asksDocuments, "chưa có tài liệu thì không tìm")
    s.apply(try event(#"{"type":"library","workspaces":[{"id":"default","name":"Cá nhân"},{"id":"w2","name":"Pháp chế"}],"documents":[{"id":"d","name":"a.pdf","path":"/a.pdf","size":"1 KB","chunks":2,"recording":false}],"conversations":[{"id":"1","title":"Hợp đồng thuê"},{"id":"2","title":"Lịch họp"}],"models":[]}"#))
    #expect(s.asksDocuments && s.workspace?.name == "Pháp chế")
    s.filter = "hop dong"
    #expect(s.filtered.map(\.id) == ["1"])
    s.filter = "Đồng"
    #expect(s.filtered.map(\.id) == ["1"])
    s.select(workspace: "w2")
    s.select(workspace: "default")
    #expect(sent == [.selectWorkspace("default")] && s.filter.isEmpty)
    s.apply(try event(#"{"type":"conversation","id":"1","messages":[{"id":1,"role":"assistant","content":"x [1]","state":"done","model":null,"tokens":null,"tokensPerSec":null,"sources":[{"number":1,"name":"a.pdf","path":"/a.pdf","place":"trang 2","text":"đoạn","cited":true}]}]}"#))
    #expect(s.messages.first?.sources?.first?.place == "trang 2")
    s.apply(try event(#"{"type":"document","id":"d","name":"họp.m4a","parts":[{"place":"ghi âm, 0:26","text":"lùi nghiệm thu"}]}"#))
    #expect(s.viewing?.parts.first?.place == "ghi âm, 0:26")
    let line = String(decoding: Command.renameWorkspace(id: "w2", name: "Nhân sự").line, as: UTF8.self)
    #expect(line.contains(#""name":"Nhân sự""#) && line.contains("renameWorkspace"))
}

@MainActor @Test func fileWorkFollowsTheCore() throws {
    func event(_ json: String) throws -> Event { try JSONDecoder().decode(Event.self, from: Data(json.utf8)) }
    let s = Store()
    s.apply(try event(#"{"type":"settings","lang":"vi","theme":"dark","uiScale":100,"offlineLock":false,"contextTokens":8192,"thinking":false,"activeModel":null,"workspace":"default","useDocuments":true}"#))
    s.apply(try event(#"{"type":"library","workspaces":[{"id":"default","name":"Cá nhân","folder":"/a/Hồ sơ"}],"documents":[{"id":"d","name":"a.pdf","path":"/a.pdf","size":"1 KB","chunks":2,"recording":false}],"conversations":[],"models":[]}"#))
    #expect(s.folder == "/a/Hồ sơ" && !s.asksDocuments)
    func answer(_ state: String, _ step: String) throws -> Event {
        try event(#"{"type":"conversation","id":"1","messages":[{"id":1,"role":"assistant","content":"","state":"\#(state)","steps":[{"number":0,"kind":"move","state":"\#(step)","path":"a.txt","to":"b/a.txt","content":null,"partial":false,"problem":null,"file":"/a/Hồ sơ/a.txt"}]}]}"#)
    }
    s.apply(try answer("streaming", "waiting"))
    #expect(s.messages[0].asksPermission && !s.messages[0].changedFiles)
    s.apply(try answer("done", "done"))
    #expect(!s.messages[0].asksPermission && s.messages[0].changedFiles)
}

@MainActor @Test func officeAndTeamFollowTheCore() throws {
    func event(_ json: String) throws -> Event { try JSONDecoder().decode(Event.self, from: Data(json.utf8)) }
    let s = Store()
    var sent: [Command] = []
    s.connect { sent.append($0) }
    s.apply(try event(#"{"type":"settings","lang":"vi","theme":"dark","uiScale":100,"offlineLock":false,"contextTokens":8192,"thinking":false,"activeModel":null,"workspace":"default","useDocuments":true,"tools":[{"id":"email","name":"Viết email","about":"x","group":"write","fields":[{"id":"tone","label":"Giọng","hint":"","kind":"choice","options":["Lịch sự"],"required":false}]}]}"#))
    #expect(s.tools.first?.fields.first?.kind == .choice)
    s.apply(try event(#"{"type":"library","workspaces":[{"id":"default","name":"Cá nhân","folder":null,"shared":true}],"documents":[{"id":"d","name":"a.pdf","path":"/a.pdf","size":"1 KB","chunks":2,"recording":false}],"conversations":[],"models":[],"tasks":[{"id":3,"title":"Gửi báo giá","assignee":"Lan","due":"","done":false,"author":"Minh"}],"templates":[{"id":"t","name":"Chào","body":"Chào {tên}","blanks":["tên"]}],"members":[{"id":"m","name":"Lan","seen":null}]}"#))
    #expect(s.workspace?.shared == true && s.tasks.first?.author == "Minh" && s.templates.first?.blanks == ["tên"] && s.members.count == 1)
    #expect(s.asksDocuments)
    s.apply(try event(#"{"type":"conversation","id":"1","messages":[{"id":1,"role":"user","content":"x","state":"done","tool":true},{"id":2,"role":"assistant","content":"|a|","state":"done","hasTable":true,"hasTasks":true}]}"#))
    #expect(!s.asksDocuments && s.messages[1].hasTable && s.messages[1].hasTasks)
    s.apply(try event(#"{"type":"comparison","old":"a","new":"b","oldName":"cũ","newName":"mới","same":1,"differences":[{"old":[["Giá ",false],["10",true]],"new":null}]}"#))
    #expect(s.comparison?.differences.first?.old?[1].changed == true && s.comparison?.differences.first?.new == nil)
    s.apply(try event(#"{"type":"invite","name":"Lan","code":"abcd"}"#))
    #expect(s.invite?.code == "abcd")
    s.start(.runTool(id: "email", values: [:]))
    #expect(sent.isEmpty && s.page == .chat, "chưa có model thì không gửi")
    func json(_ c: Command) throws -> NSDictionary { try #require(JSONSerialization.jsonObject(with: c.line) as? NSDictionary) }
    #expect(try json(.openTeam(nil)) == ["cmd": "openTeam", "arg": NSNull()])
    #expect(try json(.openTeam(.tailscale)) == ["cmd": "openTeam", "arg": "tailscale"])
    #expect(try json(.saveTemplate(id: nil, name: "a", body: "b")) == ["cmd": "saveTemplate", "arg": ["id": NSNull(), "name": "a", "body": "b"]])
    #expect(try json(.setTaskDone(id: 3, done: true)) == ["cmd": "setTaskDone", "arg": ["id": 3, "done": true]])
}
