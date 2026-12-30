// Draws the picture behind the icons of the Mac disk image, at both screen densities:
//   swift assets/dmg/draw.swift <file.tiff>    (run from the folder with Cargo.toml; layout.sh does it)
// Everything stays in the upper 330 points: Finder may show its path bar over the rest.
import AppKit

let size = CGSize(width: 640, height: 440) // a little taller than the window, whatever its title bar takes
let out = CommandLine.arguments[1]
func color(_ hex: Int, _ a: CGFloat = 1) -> NSColor {
    NSColor(srgbRed: CGFloat(hex >> 16 & 255) / 255, green: CGFloat(hex >> 8 & 255) / 255, blue: CGFloat(hex & 255) / 255, alpha: a)
}
// the bars of the app's icon
let bars = [0xa7dfd2, 0x5ea6f2, 0xff9f2a, 0xec7480, 0xb98bea]
CTFontManagerRegisterFontsForURL(URL(fileURLWithPath: "assets/font/thai.ttf") as CFURL, .process, nil)
CTFontManagerRegisterFontsForURL(URL(fileURLWithPath: "assets/font/thai-bold.ttf") as CFURL, .process, nil)
func family(_ file: String) -> String {
    let d = CTFontManagerCreateFontDescriptorsFromURL(URL(fileURLWithPath: file) as CFURL) as! [CTFontDescriptor]
    return CTFontDescriptorCopyAttribute(d[0], kCTFontNameAttribute) as! String
}
func text(_ s: String, _ font: NSFont, _ c: NSColor, _ y: CGFloat) {
    let t = NSAttributedString(string: s, attributes: [.font: font, .foregroundColor: c])
    t.draw(at: CGPoint(x: (size.width - t.size().width) / 2, y: y))
}
func pill(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat) -> NSBezierPath {
    NSBezierPath(roundedRect: CGRect(x: x - w / 2, y: y - h / 2, width: w, height: h), xRadius: min(w, h) / 2, yRadius: min(w, h) / 2)
}

func draw() {
    NSGradient(starting: color(0x2b2e30), ending: color(0x191b1c))!.draw(in: CGRect(origin: .zero, size: size), angle: 90)
    // an arrow made of sound: even bars, then a head that narrows to a point
    let tall: [CGFloat] = [8, 14, 20, 14, 8, 14, 20, 64, 46, 28, 10]
    for (i, h) in tall.enumerated() {
        let head = i >= 7
        color(bars[head ? i - 7 : i % 5], head ? 1 : 0.5).setFill()
        pill(320 + (CGFloat(i) - 5) * 13, 146, 7, h).fill()
    }
    // Finder writes the names in black or in white, depending on the Mac: this grey carries both
    color(0x757a7d).setFill()
    pill(160, 221, 112, 24).fill()
    pill(480, 221, 112, 24).fill()
    text("ลาก Vamp Live ไปใส่ Applications", NSFont(name: family("assets/font/thai-bold.ttf"), size: 17)!, color(0xeceeef), 274)
    text("Drag Vamp Live into Applications", NSFont.systemFont(ofSize: 13), color(0xa4a8ab), 304)
}

let both: [NSImageRep] = [1, 2].map { scale in
    let r = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(size.width) * scale, pixelsHigh: Int(size.height) * scale, bitsPerSample: 8,
                             samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    r.size = size
    let g = NSGraphicsContext(bitmapImageRep: r)!
    // top-left is zero, as in Finder
    let f = NSGraphicsContext(cgContext: g.cgContext, flipped: true)
    f.cgContext.translateBy(x: 0, y: size.height)
    f.cgContext.scaleBy(x: 1, y: -1)
    NSGraphicsContext.current = f
    draw()
    f.flushGraphics()
    return r
}
// one file with both; each knows its size in points, so the screen picks the sharp one
try! NSBitmapImageRep.representationOfImageReps(in: both, using: .tiff, properties: [.compressionMethod: NSBitmapImageRep.TIFFCompression.lzw.rawValue])!
    .write(to: URL(fileURLWithPath: out))
