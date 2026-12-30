// Dạng dữ liệu của `gearo-core`, xem docs/giao-thuc-loi.md.
import Foundation

public enum Lang: String, Codable, Sendable, CaseIterable { case vi, en }
public enum Theme: String, Codable, Sendable, CaseIterable { case dark, light, system }

public struct Conversation: Decodable, Sendable, Identifiable, Equatable {
    public let id: String
    public let title: String
}

public struct Workspace: Decodable, Sendable, Identifiable, Equatable {
    public let id, name: String
    /// Thư mục đã giao cho trợ lý.
    public let folder: String?
}

public struct Document: Decodable, Sendable, Identifiable, Equatable {
    public let id, name, path, size: String
    public let chunks: Int
    /// File ghi âm hoặc video, viết biên bản được.
    public let recording: Bool
}

/// Chữ đã đọc được của một tài liệu.
public struct DocumentText: Sendable, Identifiable, Equatable {
    public struct Part: Decodable, Sendable, Equatable { public let place, text: String }
    public let id, name: String
    public let parts: [Part]
}

/// Một đoạn tài liệu model đã đọc để trả lời, đánh số như trong câu trả lời.
public struct Source: Decodable, Sendable, Identifiable, Equatable {
    public let number: Int
    public let name, path, place, text: String
    public let cited: Bool
    public var id: Int { number }
}

public struct InstalledModel: Decodable, Sendable, Identifiable, Equatable {
    public let id, name, info, size: String
    public let imported: Bool
}

public struct Message: Decodable, Sendable, Equatable {
    public enum Role: String, Decodable, Sendable { case user, assistant }
    public enum State: String, Decodable, Sendable { case done, streaming, stopped, truncated, interrupted }
    public let id: Int64
    public let role: Role
    public let content: String
    public let state: State
    public let model: String?
    public let tokens: Int?
    public let tokensPerSec: Double?
    /// `nil` khi không hỏi tài liệu; rỗng khi tìm mà không thấy.
    public let sources: [Source]?
    /// Việc đã làm với file; `nil` khi không giao thư mục.
    public let steps: [Step]?
}

public struct Step: Decodable, Sendable, Identifiable, Equatable {
    public enum Kind: String, Decodable, Sendable { case read, move, word, excel, note }
    public enum State: String, Decodable, Sendable { case running, waiting, done, refused, failed, undone, cancelled }
    public let number: Int
    public let kind: Kind
    public let state: State
    /// `file` là đường dẫn đầy đủ hiện tại.
    public let path, file: String
    public let to, content, problem: String?
    public let partial: Bool
    public var id: Int { number }
}

public struct Transfer: Decodable, Sendable, Equatable {
    public enum State: String, Decodable, Sendable { case running, verifying, paused, failed }
    public let state: State
    public let text: String
    public let fraction: Double
}

public struct EngineOption: Decodable, Sendable, Identifiable, Equatable {
    public let id, name, note, version, license, size, host: String
    public let bytes: Int64
    public let installed, current, best, tested, failed: Bool
    public let transfer: Transfer?
}

public struct CatalogModel: Decodable, Sendable, Identifiable, Equatable {
    public enum Fit: String, Decodable, Sendable { case good, slow, tooBig }
    public let id, name, quantization, license, note, size, memory, host, fitNote: String
    public let bytes: Int64
    public let fit: Fit
    public let suggested: Bool
    /// Dung lượng phần tăng tốc còn thiếu của một model đã có.
    public let boost: String?
    public let boostBytes: Int64
    public let transfer: Transfer?
}

/// Model ứng dụng khác đã tải về máy này.
public struct FoundModel: Decodable, Sendable, Identifiable, Equatable {
    public let path, name, app, size, note: String
    public let fits: Bool
    public var id: String { path }
}

public struct Status: Decodable, Sendable, Equatable {
    public enum Engine: String, Decodable, Sendable { case stopped, loading, ready }
    public let machine, freeDisk, memoryUsed, memoryTotal, engineText, modelsDir: String
    public let engineState: Engine
    public let engineInstalled, importing: Bool
    /// Số tài liệu đang chờ đọc.
    public let reading: Int
    /// [đã xong, tổng số] trang của bản quét đang nhận dạng.
    public let readingPage: [Int]?
    /// [đã nghe, độ dài] tính theo giây; độ dài 0 khi chưa biết.
    public let readingTime: [Int]?
    /// [phần đang đọc, tổng số] khi viết biên bản từ bản ghi dài hơn ngữ cảnh.
    public let writingPart: [Int]?
    public let engines: [EngineOption]
    public let models: [CatalogModel]
    /// Vừa máy trước, lớn trước.
    public let found: [FoundModel]
    public let generating: String?
}

public struct Settings: Decodable, Sendable, Equatable {
    public var lang: Lang
    public var theme: Theme
    public var uiScale: Int
    public var offlineLock: Bool
    public var contextTokens: Int
    public var thinking: Bool
    public var activeModel: String?
    public var workspace: String
    public var useDocuments: Bool
}

public struct AuditEntry: Decodable, Sendable, Equatable {
    public let at: Int64
    public let action, detail: String
}

public struct Library: Decodable, Sendable, Equatable {
    public let workspaces: [Workspace]
    public let documents: [Document]
    public let conversations: [Conversation]
    public let models: [InstalledModel]
}

public enum Event: Sendable {
    case hello(protocolVersion: Int)
    case settings(Settings, Status?)
    case status(Status)
    case library(Library)
    case conversation(id: String?, [Message])
    case text(message: Int64, append: String, thinking: Bool, dropped: Int)
    case sendRejected(text: String, error: String)
    case document(DocumentText)
    case failed(String)
    case fatal(String)
    case audit([AuditEntry])
    /// Tiến trình lõi kết thúc ngoài ý muốn.
    case lost
}

extension Event: Decodable {
    private enum Key: String, CodingKey {
        case type, `protocol`, status, id, messages, message, append, thinking, dropped
        case text, error, entries, name, parts
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Key.self)
        switch try c.decode(String.self, forKey: .type) {
        case "hello": self = .hello(protocolVersion: try c.decode(Int.self, forKey: .protocol))
        case "settings":
            self = .settings(try Settings(from: decoder), try c.decodeIfPresent(Status.self, forKey: .status))
        case "status": self = .status(try c.decode(Status.self, forKey: .status))
        case "library": self = .library(try Library(from: decoder))
        case "conversation":
            self = .conversation(
                id: try c.decodeIfPresent(String.self, forKey: .id), try c.decode([Message].self, forKey: .messages))
        case "text":
            self = .text(
                message: try c.decode(Int64.self, forKey: .message), append: try c.decode(String.self, forKey: .append),
                thinking: try c.decode(Bool.self, forKey: .thinking), dropped: try c.decode(Int.self, forKey: .dropped))
        case "sendRejected":
            self = .sendRejected(
                text: try c.decode(String.self, forKey: .text), error: try c.decode(String.self, forKey: .error))
        case "document":
            self = .document(DocumentText(
                id: try c.decode(String.self, forKey: .id), name: try c.decode(String.self, forKey: .name),
                parts: try c.decode([DocumentText.Part].self, forKey: .parts)))
        case "failed": self = .failed(try c.decode(String.self, forKey: .error))
        case "fatal": self = .fatal(try c.decode(String.self, forKey: .error))
        case "audit": self = .audit(try c.decode([AuditEntry].self, forKey: .entries))
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: c, debugDescription: "unknown type \(other)")
        }
    }
}

public enum Command: Sendable, Equatable {
    case openConversation(String?)
    case send(conversation: String?, text: String)
    case editAndResend(conversation: String, message: Int64, text: String)
    case regenerate(String)
    case deleteConversation(String)
    case download(String), pauseDownload(String), discardDownload(String)
    case importModel(String), useFound(String), findModels, selectModel(String), deleteModel(String)
    case selectEngine(String), deleteEngine(String)
    case unload, loadAudit, stop
    case addRecording(path: String, workspace: String)
    case exportAudit(String), addDocuments([String]), deleteDocument(String), readDocument(String), writeMinutes(String), stopReading
    case chooseFolder(String?), decide(message: Int64, allow: [Int]), undo(Int64)
    case saveAnswer(conversation: String, message: Int64, path: String)
    case createWorkspace(String), renameWorkspace(id: String, name: String), selectWorkspace(String), deleteWorkspace(String)
    case change(Change)

    public enum Change: Sendable, Equatable {
        case lang(Lang), theme(Theme), uiScale(Int), offlineLock(Bool), contextTokens(Int), thinking(Bool), useDocuments(Bool)
    }

    /// Một dòng JSON, chưa có dấu xuống dòng.
    public var line: Data {
        let (name, arg): (String, Any?) =
            switch self {
            case .openConversation(let id): ("openConversation", id ?? NSNull())
            case .send(let c, let text): ("send", ["conversation": c ?? NSNull(), "text": text] as [String: Any])
            case .editAndResend(let c, let m, let text):
                ("editAndResend", ["conversation": c, "message": m, "text": text] as [String: Any])
            case .regenerate(let id): ("regenerate", id)
            case .deleteConversation(let id): ("deleteConversation", id)
            case .download(let id): ("download", id)
            case .pauseDownload(let id): ("pauseDownload", id)
            case .discardDownload(let id): ("discardDownload", id)
            case .importModel(let path): ("importModel", path)
            case .useFound(let path): ("useFound", path)
            case .findModels: ("findModels", nil)
            case .selectModel(let id): ("selectModel", id)
            case .deleteModel(let id): ("deleteModel", id)
            case .selectEngine(let id): ("selectEngine", id)
            case .deleteEngine(let id): ("deleteEngine", id)
            case .unload: ("unload", nil)
            case .loadAudit: ("loadAudit", nil)
            case .stop: ("stop", nil)
            case .stopReading: ("stopReading", nil)
            case .exportAudit(let path): ("exportAudit", path)
            case .addDocuments(let paths): ("addDocuments", paths)
            case .addRecording(let path, let workspace): ("addRecording", ["path": path, "workspace": workspace])
            case .deleteDocument(let id): ("deleteDocument", id)
            case .readDocument(let id): ("readDocument", id)
            case .writeMinutes(let id): ("writeMinutes", id)
            case .chooseFolder(let path): ("chooseFolder", path ?? NSNull())
            case .decide(let m, let allow): ("decide", ["message": m, "allow": allow] as [String: Any])
            case .undo(let m): ("undo", m)
            case .saveAnswer(let c, let m, let path):
                ("saveAnswer", ["conversation": c, "message": m, "path": path] as [String: Any])
            case .createWorkspace(let name): ("createWorkspace", name)
            case .renameWorkspace(let id, let name): ("renameWorkspace", ["id": id, "name": name])
            case .selectWorkspace(let id): ("selectWorkspace", id)
            case .deleteWorkspace(let id): ("deleteWorkspace", id)
            case .change(let c): ("change", c.json)
            }
        var object: [String: Any] = ["cmd": name]
        if let arg { object["arg"] = arg }
        // Chỉ gồm chuỗi, số và null nên luôn mã hóa được.
        return (try? JSONSerialization.data(withJSONObject: object, options: .withoutEscapingSlashes)) ?? Data()
    }
}

extension Command.Change {
    var json: [String: Any] {
        switch self {
        case .lang(let v): ["key": "lang", "value": v.rawValue]
        case .theme(let v): ["key": "theme", "value": v.rawValue]
        case .uiScale(let v): ["key": "uiScale", "value": v]
        case .offlineLock(let v): ["key": "offlineLock", "value": v]
        case .contextTokens(let v): ["key": "contextTokens", "value": v]
        case .thinking(let v): ["key": "thinking", "value": v]
        case .useDocuments(let v): ["key": "useDocuments", "value": v]
        }
    }
}
