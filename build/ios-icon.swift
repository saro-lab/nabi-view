import AppKit

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(1)
}

guard (3...5).contains(CommandLine.arguments.count),
      let source = NSImage(contentsOfFile: CommandLine.arguments[1]),
      let input = source.cgImage(forProposedRect: nil, context: nil, hints: nil),
      input.width == 1024, input.height == 1024,
      let colorSpace = CGColorSpace(name: CGColorSpace.sRGB)
      else { fail("Usage: ios-icon.swift source.png AppIcon.png [AppIconTinted.png [AppIconDark.png]]") }

let size = input.width
let placement = CGRect(x: 0, y: 0, width: size, height: size)

func writePNG(_ context: CGContext, to path: String) throws {
    guard let output = context.makeImage(),
          let png = NSBitmapImageRep(cgImage: output).representation(using: .png, properties: [:])
          else { fail("Cannot encode icon: \(path)") }
    try png.write(to: URL(fileURLWithPath: path))
}

func writeColorIcon(_ rgb: [CGFloat], to path: String) throws {
    guard let background = CGColor(colorSpace: colorSpace, components: rgb.map { $0 / 255 } + [1]),
          let context = CGContext(data: nil, width: size, height: size, bitsPerComponent: 8,
            bytesPerRow: size * 4, space: colorSpace, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)
          else { fail("Cannot create color icon") }
    context.setFillColor(background)
    context.fill(placement)
    context.interpolationQuality = .high
    context.draw(input, in: placement)
    try writePNG(context, to: path)
}

try writeColorIcon([249, 249, 246], to: CommandLine.arguments[2])
if CommandLine.arguments.count == 5 {
    try writeColorIcon([10, 11, 13], to: CommandLine.arguments[4])
}

if CommandLine.arguments.count >= 4 {
    guard let graySpace = CGColorSpace(name: CGColorSpace.genericGrayGamma2_2),
          let tinted = CGContext(data: nil, width: size, height: size, bitsPerComponent: 8,
            bytesPerRow: size, space: graySpace, bitmapInfo: CGImageAlphaInfo.none.rawValue)
          else { fail("Cannot create tinted icon") }
    tinted.setFillColor(CGColor(gray: 0, alpha: 1))
    tinted.fill(CGRect(x: 0, y: 0, width: size, height: size))
    tinted.interpolationQuality = .high
    tinted.draw(input, in: placement)
    try writePNG(tinted, to: CommandLine.arguments[3])
}
