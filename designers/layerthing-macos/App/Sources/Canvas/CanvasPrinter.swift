import AppKit

/// File ▸ Print: a canvas's own pixels on one sheet, turned to suit its shape and fitted to the page.
enum CanvasPrinter {
    /// Print settings for a picture of `size`: landscape when it's wider than tall, scaled to fit one
    /// sheet both ways, centred.
    static func printInfo(for size: CGSize, base: NSPrintInfo = .shared) -> NSPrintInfo {
        let info = (base.copy() as? NSPrintInfo) ?? NSPrintInfo()
        info.orientation = size.width > size.height ? .landscape : .portrait
        info.horizontalPagination = .fit
        info.verticalPagination = .fit
        info.isHorizontallyCentered = true
        info.isVerticallyCentered = true
        info.scalingFactor = 1
        return info
    }

    /// Shows the print panel as a sheet on `window`.
    static func run(_ image: CGImage, title: String, in window: NSWindow) {
        let size = CGSize(width: image.width, height: image.height)
        let info = printInfo(for: size)
        let page = PrintPictureView(image: image, fitting: info)
        let operation = NSPrintOperation(view: page, printInfo: info)
        operation.jobTitle = title
        operation.showsPrintPanel = true
        operation.showsProgressPanel = true
        operation.runModal(for: window, delegate: nil, didRun: nil, contextInfo: nil)
    }
}

/// One page: the picture, as large as the printable area allows, keeping its shape.
private final class PrintPictureView: NSView {
    private let image: CGImage

    init(image: CGImage, fitting info: NSPrintInfo) {
        self.image = image
        let paper = info.orientation == .landscape && info.paperSize.width < info.paperSize.height
            ? NSSize(width: info.paperSize.height, height: info.paperSize.width) : info.paperSize
        let area = NSSize(width: max(1, paper.width - info.leftMargin - info.rightMargin),
                          height: max(1, paper.height - info.topMargin - info.bottomMargin))
        let scale = min(area.width / CGFloat(image.width), area.height / CGFloat(image.height))
        super.init(frame: NSRect(x: 0, y: 0, width: max(1, CGFloat(image.width) * scale),
                                 height: max(1, CGFloat(image.height) * scale)))
    }

    required init?(coder: NSCoder) { nil }

    override var isFlipped: Bool { false }

    override func draw(_ dirtyRect: NSRect) {
        guard let context = NSGraphicsContext.current?.cgContext else { return }
        context.interpolationQuality = .high
        context.draw(image, in: bounds)
    }
}
