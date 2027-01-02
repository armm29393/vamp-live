// Draws the picture down the left side of the first and last page of the Windows installer. Only after changing how it looks,
// from the folder with Cargo.toml:
//   swift assets/windows/draw.swift
// Windows stretches a picture roughly, so there is one for each of the usual screen scales and the installer takes the nearest.
import AppKit

func color(_ hex: Int, _ a: CGFloat = 1) -> NSColor {
    NSColor(srgbRed: CGFloat(hex >> 16 & 255) / 255, green: CGFloat(hex >> 8 & 255) / 255, blue: CGFloat(hex & 255) / 255, alpha: a)
}
// the app's icon: five bars that make a V
let bars = [0xa7dfd2, 0x5ea6f2, 0xff9f2a, 0xec7480, 0xb98bea]
let vee: [(CGFloat, CGFloat)] = [(0, 55), (22, 91), (50, 121), (22, 91), (0, 55)]
let size = CGSize(width: 164, height: 314)

func pill(_ r: CGRect) {
    let rad = min(r.width, r.height) / 2
    NSBezierPath(roundedRect: r, xRadius: rad, yRadius: rad).fill()
}
func draw() {
    NSGradient(starting: color(0x33383b), ending: color(0x17191a))!.draw(in: CGRect(origin: .zero, size: size), angle: 90)
    for (i, (from, to)) in vee.enumerated() {
        color(bars[i]).setFill()
        pill(CGRect(x: 36 + CGFloat(i) * 20, y: 62 + from, width: 12, height: to - from))
    }
    let name = NSAttributedString(string: "Vamp Live", attributes: [.font: NSFont.systemFont(ofSize: 23, weight: .bold), .foregroundColor: color(0xeceeef)])
    name.draw(at: CGPoint(x: (size.width - name.size().width) / 2, y: 206))
    // a quiet line of sound along the foot
    let tall: [CGFloat] = [4, 7, 12, 8, 5, 9, 16, 11, 6, 4, 8, 13, 9, 5, 7, 11, 6, 4]
    for (i, h) in tall.enumerated() {
        color(0xffffff, 0.13).setFill()
        pill(CGRect(x: 14 + CGFloat(i) * 8, y: 280 - h / 2, width: 3, height: h))
    }
}

for scale in [100, 125, 150, 200] {
    let k = CGFloat(scale) / 100, w = Int((size.width * k).rounded()), h = Int((size.height * k).rounded())
    var px = [UInt8](repeating: 0, count: w * h * 4)
    px.withUnsafeMutableBytes { p in
        let c = CGContext(data: p.baseAddress, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4,
                          space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
        // top-left is zero
        c.translateBy(x: 0, y: CGFloat(h))
        c.scaleBy(x: CGFloat(w) / size.width, y: -CGFloat(h) / size.height)
        NSGraphicsContext.current = NSGraphicsContext(cgContext: c, flipped: true)
        draw()
    }
    // a BMP of the plain kind, 24 bit, its rows from the bottom up
    let row = (w * 3 + 3) / 4 * 4
    var out = Data("BM".utf8)
    func put(_ v: Int, _ bytes: Int = 4) {
        for i in 0..<bytes { out.append(UInt8(v >> (8 * i) & 255)) }
    }
    put(54 + row * h); put(0); put(54)
    put(40); put(w); put(h); put(1, 2); put(24, 2); put(0); put(row * h); put(2835); put(2835); put(0); put(0)
    for y in (0..<h).reversed() {
        for x in 0..<w {
            let at = (y * w + x) * 4
            out.append(contentsOf: [px[at + 2], px[at + 1], px[at]])
        }
        out.append(contentsOf: [UInt8](repeating: 0, count: row - w * 3))
    }
    try! out.write(to: URL(fileURLWithPath: "assets/windows/side-\(scale).bmp"))
}
