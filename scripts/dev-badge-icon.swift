// 给本地开发实例的图标加醒目的「DEV」角标，和发行版区分（由 scripts/relaunch-local.mjs 调用）。
//
// 用法：swift scripts/dev-badge-icon.swift <iconset 目录>
// 原地改写目录里的每个 PNG：底部叠一条橙色圆角横幅，中间白色粗体「DEV」。只用系统自带的 AppKit，不引入依赖。
import AppKit

let args = CommandLine.arguments
guard args.count == 2 else {
    FileHandle.standardError.write("用法：swift dev-badge-icon.swift <iconset 目录>\n".data(using: .utf8)!)
    exit(2)
}
let dir = URL(fileURLWithPath: args[1])
let files = (try? FileManager.default.contentsOfDirectory(at: dir, includingPropertiesForKeys: nil)) ?? []
var count = 0
for file in files where file.pathExtension.lowercased() == "png" {
    guard let source = NSImage(contentsOf: file),
          let cg = source.cgImage(forProposedRect: nil, context: nil, hints: nil) else { continue }
    let width = cg.width, height = cg.height
    guard let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: width, pixelsHigh: height, bitsPerSample: 8,
        samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
        bytesPerRow: 0, bitsPerPixel: 0),
          let context = NSGraphicsContext(bitmapImageRep: rep) else { continue }
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = context
    let size = CGFloat(width)
    NSImage(cgImage: cg, size: NSSize(width: width, height: height))
        .draw(in: NSRect(x: 0, y: 0, width: size, height: CGFloat(height)))
    // 横幅：占宽 84%、高 30%，贴底部留一点边距；小尺寸（16px）也要看得出是一条橙色。
    let banner = NSRect(x: size * 0.08, y: size * 0.06, width: size * 0.84, height: size * 0.30)
    let path = NSBezierPath(roundedRect: banner, xRadius: size * 0.07, yRadius: size * 0.07)
    NSColor(calibratedRed: 1.0, green: 0.42, blue: 0.0, alpha: 1.0).setFill()
    path.fill()
    NSColor.white.setStroke()
    path.lineWidth = max(1, size * 0.012)
    path.stroke()
    let font = NSFont.systemFont(ofSize: size * 0.22, weight: .black)
    let text = NSAttributedString(string: "DEV", attributes: [.font: font, .foregroundColor: NSColor.white])
    let textSize = text.size()
    text.draw(at: NSPoint(x: banner.midX - textSize.width / 2, y: banner.midY - textSize.height / 2))
    NSGraphicsContext.restoreGraphicsState()
    guard let png = rep.representation(using: .png, properties: [:]) else { continue }
    try png.write(to: file)
    count += 1
}
print("已加 DEV 角标：\(count) 张")
