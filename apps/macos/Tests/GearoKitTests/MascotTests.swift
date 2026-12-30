@testable import GearoForWork
import ImageIO
import Testing

@Test @MainActor func mascotResources() throws {
    for pose in GearoIcon.Pose.allCases {
        let source = try #require(pose.source)
        let count = CGImageSourceGetCount(source)
        #expect(count > 1)
        for index in 0..<count {
            let frame = try #require(CGImageSourceCreateImageAtIndex(source, index, nil))
            #expect(frame.width == 160 && frame.height == 160)
        }
    }
}
