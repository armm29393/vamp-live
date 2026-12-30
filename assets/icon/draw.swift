// Draws the app's icons, all sizes of both, into this folder. Only after changing how they look, from the folder with Cargo.toml:
//   swift assets/icon/draw.swift
// icon.* is the one the app comes with, orange.png the other one a person can choose. The phone.png ones fill their
// square, because a phone rounds the corners itself.
import AppKit

let here = URL(fileURLWithPath: "assets/icon")
func color(_ hex: Int, _ a: CGFloat = 1) -> CGColor {
    CGColor(srgbRed: CGFloat(hex >> 16 & 255) / 255, green: CGFloat(hex >> 8 & 255) / 255, blue: CGFloat(hex & 255) / 255, alpha: a)
}
struct Look {
    /// from the top down, or from corner to corner
    let plate: [Int], slanted: Bool, edge: CGFloat, bars: [Int]
}
let stems = Look(plate: [0x3a4044, 0x191b1c], slanted: false, edge: 0.1, bars: [0xa7dfd2, 0x5ea6f2, 0xff9f2a, 0xec7480, 0xb98bea])
let orange = Look(plate: [0xfba033, 0xf8773c, 0xea4a45], slanted: true, edge: 0.2, bars: Array(repeating: 0x1d1f20, count: 5))
/// The five bars that make the V, on a square of 1024: where each begins and ends, from the top.
let vee: [(CGFloat, CGFloat)] = [(286, 506), (372, 650), (486, 770), (372, 650), (286, 506)]

func pill(_ r: CGRect, _ rad: CGFloat) -> CGPath {
    CGPath(roundedRect: r, cornerWidth: rad, cornerHeight: rad, transform: nil)
}
func draw(_ look: Look, _ px: Int, whole: Bool = false) -> Data {
    let c = CGContext(data: nil, width: px, height: px, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!,
                      bitmapInfo: (whole ? CGImageAlphaInfo.noneSkipLast : .premultipliedLast).rawValue)!
    // top-left is zero
    c.translateBy(x: 0, y: CGFloat(px))
    c.scaleBy(x: 1, y: -1)
    let n = CGFloat(px), k = n / 1024
    // so small, bars between two pixels would run into each other: they get whole ones, and more of the square
    let tight: [Int: (edge: CGFloat, bar: CGFloat, gap: CGFloat)] = [16: (0, 2, 1), 24: (1, 3, 1), 32: (1, 4, 1)]
    let small = tight[px]
    let side = small.map { n - 2 * $0.edge } ?? 824 * k
    let plate = whole ? CGRect(x: 0, y: 0, width: n, height: n) : CGRect(x: (n - side) / 2, y: (n - side) / 2, width: side, height: side)
    let rad = side * 0.228
    c.saveGState()
    c.addPath(whole ? CGPath(rect: plate, transform: nil) : pill(plate, rad))
    c.clip()
    let g = CGGradient(colorsSpace: CGColorSpace(name: CGColorSpace.sRGB)!, colors: look.plate.map { color($0) } as CFArray, locations: nil)!
    c.drawLinearGradient(g, start: plate.origin, end: CGPoint(x: look.slanted ? plate.maxX : plate.minX, y: plate.maxY), options: [])
    c.restoreGState()
    if !whole, small == nil {
        let w = 5 * k
        c.setStrokeColor(color(0xffffff, look.edge))
        c.setLineWidth(w)
        c.addPath(pill(plate.insetBy(dx: w / 2 + k / 2, dy: w / 2 + k / 2), rad - w / 2))
        c.strokePath()
    }
    for (i, (from, to)) in vee.enumerated() {
        var r: CGRect
        if let s = small {
            let all = 5 * s.bar + 4 * s.gap, scale = side / 824
            let y = { (v: CGFloat) in (n / 2 + (v - 528) * scale * 1.08).rounded() }
            r = CGRect(x: ((n - all) / 2).rounded(.down) + CGFloat(i) * (s.bar + s.gap), y: y(from), width: s.bar, height: y(to) - y(from))
        } else {
            // a phone shows it without the empty edge around the plate
            let z = whole ? k * 1024 / 900 : k
            r = CGRect(x: n / 2 + (CGFloat(i - 2) * 128 - 44) * z, y: n / 2 + (from - 528) * z, width: 88 * z, height: (to - from) * z)
        }
        c.setFillColor(color(look.bars[i]))
        c.addPath(pill(r, small == nil ? r.width / 2 : min(r.width / 2, 1.5)))
        c.fillPath()
    }
    return NSBitmapImageRep(cgImage: c.makeImage()!).representation(using: .png, properties: [:])!
}
func write(_ d: Data, _ name: String) {
    try! d.write(to: here.appendingPathComponent(name))
}

write(draw(stems, 256), "icon.png")
write(draw(orange, 256), "orange.png")
write(draw(stems, 180, whole: true), "phone.png")
write(draw(orange, 180, whole: true), "orange-phone.png")

// Windows: every size in one file, each a PNG
let sizes = [16, 24, 32, 48, 64, 128, 256]
var head = Data(), rest = Data()
func put(_ v: Int, _ bytes: Int) {
    for i in 0..<bytes { head.append(UInt8(v >> (8 * i) & 255)) }
}
put(0, 2); put(1, 2); put(sizes.count, 2)
for s in sizes {
    let d = draw(stems, s)
    put(s % 256, 1); put(s % 256, 1); put(0, 2); put(1, 2); put(32, 2); put(d.count, 4); put(6 + 16 * sizes.count + rest.count, 4)
    rest.append(d)
}
write(head + rest, "icon.ico")

// the Mac puts its own together
let set = FileManager.default.temporaryDirectory.appendingPathComponent("vamp-\(ProcessInfo.processInfo.processIdentifier).iconset")
try! FileManager.default.createDirectory(at: set, withIntermediateDirectories: true)
for s in [16, 32, 128, 256, 512] {
    try! draw(stems, s).write(to: set.appendingPathComponent("icon_\(s)x\(s).png"))
    try! draw(stems, s * 2).write(to: set.appendingPathComponent("icon_\(s)x\(s)@2x.png"))
}
let p = try! Process.run(URL(fileURLWithPath: "/usr/bin/iconutil"), arguments: ["-c", "icns", set.path, "-o", here.appendingPathComponent("icon.icns").path])
p.waitUntilExit()
try! FileManager.default.removeItem(at: set)
exit(p.terminationStatus)
