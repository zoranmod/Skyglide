// Verify the Windows maintainer's release signatures with the pinned public key.
// Read only the manifest from stdin. Never load code from a downloaded package.
import CryptoKit
import Foundation

struct Entry: Decodable {
    let size: Int
    let sha256, signature: String
}
enum Verification: Error { case invalid }
func bytes(_ hex: String, count: Int) throws -> Data {
    let h = Array(hex.utf8)
    guard h.count == count * 2 else { throw Verification.invalid }
    return try Data(stride(from: 0, to: h.count, by: 2).map { i in
        guard let b = UInt8(String(decoding: h[i...i+1], as: UTF8.self), radix: 16) else {
            throw Verification.invalid
        }
        return b
    })
}
func verify() throws {
    let key = try Curve25519.Signing.PublicKey(rawRepresentation: bytes(CommandLine.arguments[1], count: 32))
    let records = try JSONDecoder().decode([String: Entry].self, from: FileHandle.standardInput.readDataToEndOfFile())
    guard records.count == 5 else { throw Verification.invalid }
    for (name, entry) in records {
        let msg = "SkyGlide update v1\n\(name)\n\(entry.size)\n\(entry.sha256)\n"
        guard key.isValidSignature(try bytes(entry.signature, count: 64), for: Data(msg.utf8)) else {
            throw Verification.invalid
        }
    }
}
do { try verify() } catch { exit(1) }
