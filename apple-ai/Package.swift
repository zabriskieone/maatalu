// swift-tools-version:5.9
// A tiny command-line helper that lets Maatalu use Apple's on-device language model (the Foundation Models
// framework, macOS 26 with Apple Intelligence) for summaries and Ask. Built by scripts/apple-ai.sh.
import PackageDescription

let package = Package(
    name: "maatalu-apple-ai",
    platforms: [.macOS("26.0")],
    targets: [.executableTarget(name: "maatalu-apple-ai", path: "Sources/maatalu-apple-ai")]
)
