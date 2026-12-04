import AppKit

/// Prints one canvas's own pixels, fitted to the sheet and centred. A first version: one canvas, one sheet.
enum CanvasPrinter {
    /// Print settings for an image of `size` pixels: whole image on one sheet, turned to landscape when
    /// the image is wider than tall.
    static func printInfo(for size: CGSize, base: NSPrintInfo = .shared) -> NSPrintInfo {
        let info = base.copy() as! NSPrintInfo
        info.orientation = size.width > size.height ? .landscape : .portrait
        info.horizontalPagination = .fit
        info.verticalPagination = .fit
        info.isHorizontallyCentered = true
        info.isVerticallyCentered = true
        return info
    }

    static func run(_ image: CGImage, title: String, in window: NSWindow) {
        let size = CGSize(width: image.width, height: image.height)
        let view = NSImageView(frame: NSRect(origin: .zero, size: size))
        view.image = NSImage(cgImage: image, size: size)
        view.imageScaling = .scaleAxesIndependently
        let operation = NSPrintOperation(view: view, printInfo: printInfo(for: size))
        operation.jobTitle = title
        operation.runModal(for: window, delegate: nil, didRun: nil, contextInfo: nil)
    }
}
