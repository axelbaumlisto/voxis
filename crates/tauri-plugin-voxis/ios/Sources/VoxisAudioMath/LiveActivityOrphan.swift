import Foundation

public enum LiveActivityPhase: String, Sendable {
    case recording
    case transcribing
    case idle
}

public struct OrphanCandidate: Equatable, Sendable {
    public let phase: LiveActivityPhase
    public let startedAt: Date

    public init(phase: LiveActivityPhase, startedAt: Date) {
        self.phase = phase
        self.startedAt = startedAt
    }
}

public enum LiveActivityOrphanPolicy {
    public static func isOrphan(_ candidate: OrphanCandidate, now: Date) -> Bool {
        candidate.phase == .recording
    }

    public static func orphans(in candidates: [OrphanCandidate], now: Date) -> [OrphanCandidate] {
        candidates.filter { isOrphan($0, now: now) }
    }
}
