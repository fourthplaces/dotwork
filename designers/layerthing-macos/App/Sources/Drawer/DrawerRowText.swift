import Foundation

/// Words for the drawer's Activity and Log rows: one time format, canvas names, and the text ⌘C copies.
enum DrawerRowText {
    /// Clock time to the second, as both tables show it: "14:03:22", or "2:03:22 PM".
    static func clock(_ date: Date, locale: Locale = .autoupdatingCurrent, timeZone: TimeZone = .autoupdatingCurrent) -> String {
        var style = Date.FormatStyle.dateTime.hour().minute().second()
        style.locale = locale
        style.timeZone = timeZone
        return date.formatted(style)
    }

    /// How long ago, for the help tag on a time: "3 minutes ago".
    static func relative(_ date: Date, to now: Date = Date(), locale: Locale = .autoupdatingCurrent) -> String {
        let formatter = RelativeDateTimeFormatter()
        formatter.dateTimeStyle = .named
        formatter.unitsStyle = .full
        formatter.locale = locale
        return formatter.localizedString(for: date, relativeTo: now)
    }

    /// A canvas by its title with its id after it, "Flux (c3)", or the id alone once it's gone.
    static func canvasName(id: String, title: String?) -> String {
        guard let title, !title.isEmpty, title != id else { return id }
        return "\(title) (\(id))"
    }

    /// One copied row: the fields joined by tabs, each on one line so the row stays one line.
    static func copiedRow(_ fields: [String]) -> String {
        fields.map { field in
            field.split(whereSeparator: { $0 == "\t" || $0.isNewline }).joined(separator: " ")
        }.joined(separator: "\t")
    }

    /// Copied rows, one per line.
    static func copiedRows(_ rows: [[String]]) -> String {
        rows.map(copiedRow).joined(separator: "\n")
    }
}
