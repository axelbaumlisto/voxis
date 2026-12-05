import XCTest
@testable import VoxisAudioMath

final class LiveActivityOrphanTests: XCTestCase {
    private let now = Date(timeIntervalSince1970: 1_797_000_000)

    func testAFreshProcessOwnsNoRecordingActivitySoARecordingCardIsAnOrphan() {
        let card = OrphanCandidate(phase: .recording, startedAt: now.addingTimeInterval(-39_060))
        XCTAssertTrue(LiveActivityOrphanPolicy.isOrphan(card, now: now), "a card still saying Recording with no owning process must be ended on launch")
    }

    func testAFreshProcessEndsAnOrphanHoweverLongAgoItStarted() {
        let minuteOld = OrphanCandidate(phase: .recording, startedAt: now.addingTimeInterval(-60))
        let overnight = OrphanCandidate(phase: .recording, startedAt: now.addingTimeInterval(-39_060))
        XCTAssertEqual(LiveActivityOrphanPolicy.orphans(in: [minuteOld, overnight], now: now).count, 2)
    }

    func testATranscribingCardIsLeftToThePipelineThatWillFinishIt() {
        let card = OrphanCandidate(phase: .transcribing, startedAt: now.addingTimeInterval(-5))
        XCTAssertFalse(LiveActivityOrphanPolicy.isOrphan(card, now: now))
    }

    func testAnIdleCardIsNotAnOrphanButStillNeedsDismissingBeforeANewOneStarts() {
        let idle = OrphanCandidate(phase: .idle, startedAt: now)
        XCTAssertFalse(LiveActivityOrphanPolicy.isOrphan(idle, now: now))
    }

    func testNoCardsMeansNoOrphans() {
        XCTAssertTrue(LiveActivityOrphanPolicy.orphans(in: [], now: now).isEmpty)
    }
}
