import SwiftUI
import CoreText

// MARK: - Monokrom Fabric Editorial Fonts (1:1 with Prism UI fabricFonts.ts)

public enum FabricFont {
    public static func registerAll() {
        let urls = (Bundle.main.urls(forResourcesWithExtension: "ttf", subdirectory: "Fonts") ?? [])
            + (Bundle.main.urls(forResourcesWithExtension: "ttf", subdirectory: nil) ?? [])
        for url in urls {
            CTFontManagerRegisterFontsForURL(url as CFURL, .process, nil)
        }
    }

    public static func condensed(_ size: CGFloat, black: Bool = false) -> Font {
        Font.custom(black ? "FabricSansDisplayTrial-BlackCond" : "FabricSansDisplayTrial-MediumCond", size: size)
    }

    public static func serif(_ size: CGFloat, weight: Font.Weight = .regular) -> Font {
        let name: String
        switch weight {
        case .bold, .heavy, .black: name = "FabricSerifTrial-Bold"
        case .medium, .semibold: name = "FabricSerifTrial-Medium"
        default: name = "FabricSerifTrial-Regular"
        }
        return Font.custom(name, size: size)
    }

    public static func sans(_ size: CGFloat, weight: Font.Weight = .regular) -> Font {
        let name: String
        switch weight {
        case .bold, .heavy, .black: name = "FabricSansTrial-Bold"
        case .medium, .semibold: name = "FabricSansTrial-Medium"
        default: name = "FabricSansTrial-Regular"
        }
        return Font.custom(name, size: size)
    }
}

// MARK: - Exact 22-Post Prism Broadsheet Model & 7 Layout Engines (1:1 with data.ts & engine.ts)

public enum StudyPostType: String, Sendable {
    case story, update, reference, event, aid, business, need, person, action
}

public enum StudyWeight: String, Sendable {
    case heavy, medium, light
}

public struct StudyPost: Identifiable, Hashable, Sendable {
    public let id: String
    public let type: StudyPostType
    public let tags: [String]
    public let weight: StudyWeight
    public let priority: Int
    public let title: String
    public let body: String
    public let kicker: String
    public let byline: String?
    public let timestamp: String?
    public let deck: String?
    public let hasMedia: Bool
    public let address: String?
    public let city: String?
    public let dateMonth: String?
    public let dateDay: String?
    public let dateDetail: String?
    public let cost: String?
    public let statusState: String?
    public let deadline: String?
    public let sourceName: String
    public let linkLabel: String

    public var isResourcePanel: Bool {
        type == .aid || type == .reference
    }

    public var factsLine: String {
        [dateDetail, city, cost, statusState].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " · ")
    }

    public var itemLeadLabel: String {
        if type == .event, let m = dateMonth, let d = dateDay {
            return "\(m) \(d)"
        }
        return kicker
    }

    public var firstParagraph: String {
        body.components(separatedBy: "\n\n").first ?? body
    }

    public var paragraphs: [String] {
        body.components(separatedBy: "\n\n").filter { !$0.isEmpty }
    }
}

public enum StudyLayoutEngine: String, CaseIterable, Identifiable, Sendable {
    case study = "study"
    case balanced = "balanced"
    case columns = "columns"
    case spine = "spine"
    case packages = "packages"
    case front = "front"
    case equal = "equal"

    public var id: String { rawValue }
    public var label: String {
        switch self {
        case .study: return "Study (fixed slots)"
        case .balanced: return "Balanced rows"
        case .columns: return "Column flow"
        case .spine: return "Mock A: spine rows"
        case .packages: return "Mock B: topic packages"
        case .front: return "Mock C: front page, then rows"
        case .equal: return "Equal cards"
        }
    }
}

public enum StudyFixture: String, CaseIterable, Identifiable, Sendable {
    case standard = "standard"
    case long = "long"
    case noImages = "no-images"

    public var id: String { rawValue }
    public var label: String {
        switch self {
        case .standard: return "Standard"
        case .long: return "Long titles"
        case .noImages: return "No images"
        }
    }
}

public enum StudyCellRole: String, Sendable {
    case lead, supporting, brief, neighborhood, ledger, equal, spine, second, item
}

public struct StudyCell: Identifiable, Sendable {
    public let id: String
    public let role: StudyCellRole
    public let hasImage: Bool
    public let rank: Int
}

public struct StudySpineRow: Identifiable, Sendable {
    public var id: String { anchor.id }
    public let isFeature: Bool
    public let anchor: StudyCell
    public let second: StudyCell?
    public let list: [StudyCell]
}

public enum StudyBand: Identifiable, Sendable {
    case lead(id: String, label: String, lead: [StudyCell], supporting: [StudyCell], briefs: [StudyCell])
    case trios(id: String, label: String, rows: [[StudyCell]])
    case ledger(id: String, label: String, cells: [StudyCell])
    case equal(id: String, cells: [StudyCell])
    case fittedRows(id: String, label: String, isLedger: Bool, cols: Int, rows: [[[StudyCell]]])
    case fittedColumns(id: String, label: String, columns: [[StudyCell]])
    case spineRow(id: String, row: StudySpineRow)
    case package(id: String, label: String, sublabel: String, isTinted: Bool, rows: [StudySpineRow], tail: [[StudyCell]])

    public var id: String {
        switch self {
        case .lead(let id, _, _, _, _),
             .trios(let id, _, _),
             .ledger(let id, _, _),
             .equal(let id, _),
             .fittedRows(let id, _, _, _, _),
             .fittedColumns(let id, _, _),
             .spineRow(let id, _),
             .package(let id, _, _, _, _, _):
            return id
        }
    }
}

public struct StudyCategory: Identifiable, Sendable {
    public let slug: String
    public let label: String
    public var id: String { slug }
}

public enum StudyData {
    public static let categories: [StudyCategory] = [
        .init(slug: "community", label: "Community"),
        .init(slug: "housing", label: "Housing"),
        .init(slug: "food", label: "Food"),
        .init(slug: "events", label: "Events"),
        .init(slug: "transportation", label: "Getting Around"),
    ]

    public static let resourceTypes: [(id: String, label: String)] = [
        ("all", "All resources"),
        ("aid", "Help & services"),
        ("need", "Volunteer needs"),
        ("action", "Actions"),
        ("reference", "Guides"),
        ("business", "Local services"),
    ]

    private static let longTitles: [String: String] = [
        "library-night-hours": "Three Neighborhood Libraries Test Later Weeknight Hours for Students, Shift Workers, Families, and Everyone Who Needs a Quiet Place After Dinner",
        "block-club-tool-library": "A Block Club’s Volunteer-Run Tool Library Makes Home Repairs, Garden Work, and Hard-Won Practical Knowledge a Shared Affair",
        "tenant-letter-clinic": "Tenant Letter Clinic Offers Step-by-Step Help Organizing Photographs, Dates, Repair Requests, Landlord Responses, and Copies for Personal Records",
        "food-shelf-eligibility": "Before You Go: Understanding Residency, Identification, Household, Visit-Frequency, and Pickup Notes in a Sample Food-Shelf Listing",
    ]

    public static let basePosts: [StudyPost] = [
        StudyPost(
            id: "neighbors-build-cold-weather-network", type: .story, tags: ["community", "housing"], weight: .heavy, priority: 100,
            title: "The Neighbors Who Keep Showing Up, One Grocery Box at a Time",
            body: "The work begins with a folding table, a stack of boxes, and a list of neighbors. Before the first car leaves, volunteers check the route together: who needs a call, who has stairs, and who might welcome a few minutes of conversation.\n\nIn this fictional neighborhood network, residents take turns packing groceries and making a short delivery round. The same driver returns each week whenever possible, making the handoff a familiar part of the day.\n\nOrganizers keep the arrangement small enough to sustain. A backup driver covers missed shifts, and volunteers pass questions about food access or other support to people equipped to answer them.\n\nThis is sample reporting for a design prototype. The drawing stands in for a photograph; it does not depict the people or place described here.",
            kicker: "Community", byline: "By Mara Ellison", timestamp: "Sep. 14, 2026",
            deck: "A neighborhood delivery network pairs familiar faces with a dependable weekly route, bringing groceries and a little company to people who cannot easily get out.",
            hasMedia: true, address: nil, city: "Minneapolis", dateMonth: nil, dateDay: nil, dateDetail: nil, cost: nil, statusState: nil, deadline: nil,
            sourceName: "MN Together design fixture", linkLabel: "Read story"
        ),
        StudyPost(
            id: "library-night-hours", type: .update, tags: ["community", "education"], weight: .medium, priority: 94,
            title: "Three Libraries Test Later Weeknight Hours",
            body: "A fictional pilot would keep three neighborhood library branches open until 9 p.m. on Tuesdays and Thursdays.\n\nThe example schedule is meant to show how a concise service update can appear beside a longer feature. It is not a current library announcement.",
            kicker: "Public Life", byline: "Staff report", timestamp: "Sep. 13, 2026",
            deck: "The sample pilot adds evening study, computer, and meeting-room access at three neighborhood branches through December.",
            hasMedia: true, address: nil, city: "Saint Paul", dateMonth: nil, dateDay: nil, dateDetail: nil, cost: nil, statusState: nil, deadline: nil,
            sourceName: "MN Together design fixture", linkLabel: "Read update"
        ),
        StudyPost(
            id: "block-club-tool-library", type: .story, tags: ["community", "neighborhoods"], weight: .medium, priority: 91,
            title: "A Block Club’s Tool Library Makes Repairs a Shared Affair",
            body: "A south Minneapolis block club has turned an unused garage into a fictional lending library for drills, ladders, garden tools, and basic repair kits.\n\nMembers pair each checkout with a short safety orientation. Monthly repair afternoons give new borrowers a chance to learn from neighbors with more experience.",
            kicker: "Neighbor to Neighbor", byline: "By Eliza North", timestamp: "Sep. 12, 2026",
            deck: "A shared garage of tools helps renters and homeowners finish small repairs while trading practical knowledge across generations.",
            hasMedia: false, address: nil, city: "Minneapolis", dateMonth: nil, dateDay: nil, dateDetail: nil, cost: nil, statusState: nil, deadline: nil,
            sourceName: "MN Together design fixture", linkLabel: "Read story"
        ),
        StudyPost(
            id: "school-meal-map", type: .reference, tags: ["resources", "food"], weight: .light, priority: 89,
            title: "How to Read the Fall School-Meal Map",
            body: "This sample explainer shows how families might compare hours, eligibility notes, and pickup instructions without losing important details.\n\nAll locations and schedules in this design study are fictional.",
            kicker: "Explainer", byline: "MN Together desk", timestamp: "Sep. 12, 2026",
            deck: "A plain-language guide to the fields families should check before choosing a meal site.",
            hasMedia: false, address: nil, city: nil, dateMonth: nil, dateDay: nil, dateDetail: nil, cost: nil, statusState: nil, deadline: nil,
            sourceName: "MN Together design fixture", linkLabel: "Read guide"
        ),
        StudyPost(
            id: "river-cleanup-lessons", type: .story, tags: ["environment", "community"], weight: .light, priority: 87,
            title: "What the River Cleanup Crew Found After the Rain",
            body: "A fictional volunteer crew sorted what it collected along a river path and found that the smallest debris was also the hardest to remove.\n\nThe group plans to use the findings to change where it places collection bags during future events.",
            kicker: "Environment", byline: "By Jonah Bell", timestamp: "Sep. 11, 2026",
            deck: "A volunteer team’s careful tally changed how it plans the next cleanup.",
            hasMedia: false, address: nil, city: "Saint Paul", dateMonth: nil, dateDay: nil, dateDetail: nil, cost: nil, statusState: nil, deadline: nil,
            sourceName: "MN Together design fixture", linkLabel: "Read story"
        ),
        StudyPost(
            id: "weekend-community-notebook", type: .update, tags: ["community", "events"], weight: .light, priority: 85,
            title: "The Weekend Community Notebook",
            body: "A compact collection of fictional neighborhood gatherings, public meetings, and volunteer sessions for testing a brief editorial format.\n\nThe entries demonstrate information hierarchy only and do not describe live events.",
            kicker: "In Brief", byline: "Staff report", timestamp: "Sep. 11, 2026",
            deck: "Five sample gatherings worth knowing about this weekend.",
            hasMedia: false, address: nil, city: nil, dateMonth: nil, dateDay: nil, dateDetail: nil, cost: nil, statusState: nil, deadline: nil,
            sourceName: "MN Together design fixture", linkLabel: "Open notebook"
        ),
        StudyPost(
            id: "youth-mural-workshop", type: .event, tags: ["events", "arts"], weight: .medium, priority: 82,
            title: "Youth Mural Workshop Opens Its Doors to New Painters",
            body: "Teaching artists will demonstrate surface preparation, color mixing, and collaborative sketching in this fictional workshop. No prior painting experience is assumed.",
            kicker: "Arts", byline: nil, timestamp: "Sep. 10, 2026",
            deck: "A sample hands-on workshop invites teenagers to help develop a neighborhood mural concept.",
            hasMedia: false, address: "Example Arts Hall", city: "Minneapolis", dateMonth: "SEP", dateDay: "19", dateDetail: "Sat, Sep 19, 10:00 AM", cost: "Example: free", statusState: nil, deadline: nil,
            sourceName: "MN Together design fixture", linkLabel: "View event"
        ),
        StudyPost(
            id: "bus-stop-benches", type: .story, tags: ["transportation", "community"], weight: .medium, priority: 80,
            title: "The Long Campaign for Five More Bus-Stop Benches",
            body: "Residents began documenting how long riders stood at five busy transfer points. Their fictional campaign paired photographs with a simple count of older adults and families waiting at each stop.\n\nThe resulting proposal shows how a small piece of street furniture can become a question of access and dignity.",
            kicker: "Getting Around", byline: "By Neve Ortiz", timestamp: "Sep. 9, 2026",
            deck: "Residents made the case for seating with patient observation, public testimony, and a map of the people each stop serves.",
            hasMedia: false, address: nil, city: "Saint Paul", dateMonth: nil, dateDay: nil, dateDetail: nil, cost: nil, statusState: nil, deadline: nil,
            sourceName: "MN Together design fixture", linkLabel: "Read story"
        ),
        StudyPost(
            id: "tenant-letter-clinic", type: .aid, tags: ["resources", "housing"], weight: .medium, priority: 78,
            title: "Tenant Letter Clinic Offers Help Organizing Repair Requests",
            body: "This fictional clinic helps renters turn notes and photographs into a dated repair request. It is not legal advice or a real service listing.",
            kicker: "Housing help", byline: nil, timestamp: "Sep. 9, 2026",
            deck: "A sample drop-in clinic focuses on documenting maintenance problems clearly and keeping copies.",
            hasMedia: false, address: "Example Community Room", city: "Minneapolis", dateMonth: nil, dateDay: nil, dateDetail: "Tue, Sep 22, 5:30 PM", cost: "Example: free", statusState: "Example listing", deadline: nil,
            sourceName: "MN Together design fixture", linkLabel: "View details"
        ),
        StudyPost(
            id: "garden-harvest-table", type: .event, tags: ["events", "food"], weight: .light, priority: 76,
            title: "Garden Harvest Table and Seed Swap",
            body: "Neighbors can bring labeled seeds or extra produce to this fictional event listing. The example demonstrates date, location, and cost fields.",
            kicker: "Saturday", byline: nil, timestamp: "Sep. 8, 2026",
            deck: "A sample all-ages harvest table pairs a produce exchange with seed-saving demonstrations.",
            hasMedia: false, address: "Example Garden Lot", city: "Saint Paul", dateMonth: "SEP", dateDay: "26", dateDetail: "Sat, Sep 26, 9:00 AM", cost: "Example: free", statusState: nil, deadline: nil,
            sourceName: "MN Together design fixture", linkLabel: "View event"
        ),
        StudyPost(
            id: "bicycle-repair-hours", type: .business, tags: ["resources", "transportation"], weight: .light, priority: 74,
            title: "Open Bench Hours for Basic Bicycle Repairs",
            body: "A fictional community repair bench offers stands and common tools for small adjustments. The listing avoids operational contact information because it is example content.",
            kicker: "Repair", byline: nil, timestamp: "Sep. 7, 2026",
            deck: "A sample open shop provides tools and guidance for flats, brakes, and fit checks.",
            hasMedia: false, address: "Example Mobility Workshop", city: "Minneapolis", dateMonth: nil, dateDay: nil, dateDetail: nil, cost: nil, statusState: "Example listing", deadline: nil,
            sourceName: "MN Together design fixture", linkLabel: "View details"
        ),
        StudyPost(
            id: "newcomer-language-tables", type: .event, tags: ["events", "education"], weight: .medium, priority: 72,
            title: "Newcomer Language Tables Begin a Six-Week Session",
            body: "Volunteer facilitators lead small fictional conversation groups organized around everyday tasks such as transit, school forms, and grocery shopping.",
            kicker: "Learning", byline: nil, timestamp: "Sep. 6, 2026",
            deck: "A sample series makes room for English practice through ordinary conversation and shared meals.",
            hasMedia: false, address: "Example Learning Center", city: "Saint Paul", dateMonth: "SEP", dateDay: "24", dateDetail: "Thu, Sep 24, 6:00 PM", cost: "Example: free", statusState: nil, deadline: nil,
            sourceName: "MN Together design fixture", linkLabel: "View event"
        ),
        StudyPost(
            id: "pantry-delivery-drivers", type: .need, tags: ["resources", "volunteer", "food"], weight: .medium, priority: 70,
            title: "Sample Pantry Route Seeks Six Thursday Drivers",
            body: "This fictional request asks drivers to collect packed grocery boxes and follow a short delivery route. It is included only to test eligibility and schedule details.",
            kicker: "Volunteer need", byline: nil, timestamp: "Sep. 6, 2026",
            deck: "A prototype volunteer listing shows commitment, route, and access details without hiding them.",
            hasMedia: true, address: nil, city: "Minneapolis", dateMonth: nil, dateDay: nil, dateDetail: "Thu, Sep 24, 3:30 PM", cost: nil, statusState: "Example need", deadline: "Example deadline: Sep. 20",
            sourceName: "MN Together design fixture", linkLabel: "View details"
        ),
        StudyPost(
            id: "northside-housing-data", type: .reference, tags: ["housing", "civic"], weight: .medium, priority: 68,
            title: "A Reader’s Guide to Northside Housing Data",
            body: "This fictional reference explains the difference between asking rent, contracted rent, and total housing cost. It also notes where averages can obscure conditions faced by lower-income households.\n\nThe article demonstrates how context can keep a compact data story from overstating its evidence.",
            kicker: "Reading the numbers", byline: "By Amina Cole", timestamp: "Sep. 5, 2026",
            deck: "Three definitions that change what a rent chart appears to say.",
            hasMedia: false, address: nil, city: nil, dateMonth: nil, dateDay: nil, dateDetail: nil, cost: nil, statusState: nil, deadline: nil,
            sourceName: "MN Together design fixture", linkLabel: "Read guide"
        ),
        StudyPost(
            id: "small-business-window", type: .person, tags: ["community", "business"], weight: .light, priority: 66,
            title: "From the Window: A Baker Watches the Block Wake Up",
            body: "A fictional first-person column follows the two quiet hours before a neighborhood bakery opens. Deliveries, bus riders, and dog walkers make an informal clock.\n\nThe piece exists to test a portrait-led profile within the broader edition.",
            kicker: "People", byline: "As told to MN Together", timestamp: "Sep. 4, 2026",
            deck: "An early-morning view of one block, told by the person who turns on its first lights.",
            hasMedia: true, address: nil, city: "Minneapolis", dateMonth: nil, dateDay: nil, dateDetail: nil, cost: nil, statusState: nil, deadline: nil,
            sourceName: "MN Together design fixture", linkLabel: "Read profile"
        ),
        StudyPost(
            id: "free-tax-prep-orientation", type: .aid, tags: ["resources", "money"], weight: .medium, priority: 64,
            title: "Free Tax-Preparation Orientation for First-Time Filers",
            body: "This fictional orientation explains what documents a filer may need and how a sample appointment process works. It does not offer tax advice or represent a live program.",
            kicker: "Money", byline: nil, timestamp: "Sep. 3, 2026",
            deck: "A sample orientation helps first-time filers assemble documents before an appointment.",
            hasMedia: false, address: "Example Service Center", city: "Saint Paul", dateMonth: nil, dateDay: nil, dateDetail: "Sat, Oct 3, 11:00 AM", cost: "Example: free", statusState: "Example listing", deadline: nil,
            sourceName: "MN Together design fixture", linkLabel: "View details"
        ),
        StudyPost(
            id: "winter-coat-sorting", type: .action, tags: ["resources", "volunteer"], weight: .light, priority: 62,
            title: "Coat-Sorting Shift Needs Careful Labelers",
            body: "A fictional volunteer shift sorts donated coats by size and condition. The listing is designed to show physical requirements and a defined end time.",
            kicker: "Give time", byline: nil, timestamp: "Sep. 3, 2026",
            deck: "A sample two-hour shift prepares winter clothing for distribution.",
            hasMedia: false, address: "Example Donation Hub", city: "Minneapolis", dateMonth: nil, dateDay: nil, dateDetail: "Sun, Sep 27, 1:00 PM", cost: nil, statusState: "Example need", deadline: "Example deadline: Sep. 25",
            sourceName: "MN Together design fixture", linkLabel: "View details"
        ),
        StudyPost(
            id: "after-school-tutors", type: .need, tags: ["resources", "volunteer", "education"], weight: .medium, priority: 60,
            title: "After-School Reading Partners Requested for Tuesdays",
            body: "This fictional program pairs adult volunteers with elementary readers for a ten-week session. It is included to test recurring schedules and commitment details.",
            kicker: "Volunteer need", byline: nil, timestamp: "Sep. 2, 2026",
            deck: "A prototype listing clearly states the weekly commitment for prospective reading partners.",
            hasMedia: false, address: "Example Elementary School", city: "Saint Paul", dateMonth: nil, dateDay: nil, dateDetail: "Tue, Sep 29, 3:30 PM", cost: nil, statusState: "Example need", deadline: "Example deadline: Sep. 21",
            sourceName: "MN Together design fixture", linkLabel: "View details"
        ),
        StudyPost(
            id: "food-shelf-eligibility", type: .reference, tags: ["resources", "food"], weight: .light, priority: 58,
            title: "Before You Go: Understanding Sample Food-Shelf Eligibility Notes",
            body: "This fictional reference shows how a resource page can spell out residency, identification, household, and visit-frequency details in full sentences.",
            kicker: "Know before you go", byline: nil, timestamp: "Sep. 2, 2026",
            deck: "A sample checklist keeps eligibility details visible before a trip.",
            hasMedia: false, address: nil, city: "Twin Cities", dateMonth: nil, dateDay: nil, dateDetail: nil, cost: nil, statusState: "Example guide", deadline: nil,
            sourceName: "MN Together design fixture", linkLabel: "Read guide"
        ),
        StudyPost(
            id: "community-fridge-stewards", type: .action, tags: ["resources", "volunteer", "food"], weight: .light, priority: 56,
            title: "Community Fridge Seeks Weekend Cleaning Stewards",
            body: "A fictional rotation asks volunteers to wipe shelves, record temperatures, and discard unsafe items according to posted guidance.",
            kicker: "Give time", byline: nil, timestamp: "Sep. 1, 2026",
            deck: "A sample stewardship role lists tasks plainly and keeps the shift short.",
            hasMedia: false, address: "Example Community Fridge", city: "Minneapolis", dateMonth: nil, dateDay: nil, dateDetail: "Sat, Sep 26, 10:00 AM", cost: nil, statusState: "Example need", deadline: nil,
            sourceName: "MN Together design fixture", linkLabel: "View details"
        ),
        StudyPost(
            id: "renters-record-keeping", type: .reference, tags: ["resources", "housing"], weight: .light, priority: 54,
            title: "A Simple Record-Keeping Checklist for Renters",
            body: "Keep dated copies of notices, requests, responses, receipts, and photographs together. This fictional reference demonstrates a practical checklist and does not provide legal advice.",
            kicker: "Housing help", byline: nil, timestamp: "Aug. 31, 2026",
            deck: "A sample checklist for keeping repair requests and responses in one place.",
            hasMedia: false, address: nil, city: nil, dateMonth: nil, dateDay: nil, dateDetail: nil, cost: nil, statusState: "Example guide", deadline: nil,
            sourceName: "MN Together design fixture", linkLabel: "Read guide"
        ),
        StudyPost(
            id: "autumn-walk-audit", type: .event, tags: ["events", "transportation"], weight: .light, priority: 52,
            title: "Autumn Walk Audit Maps Difficult Crossings",
            body: "Participants in this fictional event note signal timing, curb conditions, lighting, and places where a route feels unclear. The sample emphasizes what to bring and how long the walk lasts.",
            kicker: "Public realm", byline: nil, timestamp: "Aug. 30, 2026",
            deck: "A sample guided walk records barriers along a neighborhood route.",
            hasMedia: false, address: "Example Transit Station", city: "Saint Paul", dateMonth: "SEP", dateDay: "20", dateDetail: "Sun, Sep 20, 2:00 PM", cost: "Example: free", statusState: nil, deadline: nil,
            sourceName: "MN Together design fixture", linkLabel: "View event"
        ),
    ]

    public static func posts(for fixture: StudyFixture) -> [StudyPost] {
        basePosts.map { p in
            let title = (fixture == .long ? longTitles[p.id] : nil) ?? p.title
            let hasMedia = fixture == .noImages ? false : p.hasMedia
            return StudyPost(
                id: p.id, type: p.type, tags: p.tags, weight: p.weight, priority: p.priority,
                title: title, body: p.body, kicker: p.kicker, byline: p.byline, timestamp: p.timestamp,
                deck: p.deck, hasMedia: hasMedia, address: p.address, city: p.city,
                dateMonth: p.dateMonth, dateDay: p.dateDay, dateDetail: p.dateDetail, cost: p.cost,
                statusState: p.statusState, deadline: p.deadline, sourceName: p.sourceName, linkLabel: p.linkLabel
            )
        }
    }

    // MARK: - Layout Engine (1:1 parity across all 7 engines)

    private static func approxHeight(_ p: StudyPost, role: StudyCellRole, colWidth: CGFloat) -> CGFloat {
        if role == .item {
            let chars = CGFloat(p.itemLeadLabel.count + p.title.count + 2)
            return ceil(chars / max(18, colWidth / 8.5)) * 22 + 25
        }
        let hasPhoto = p.hasMedia && [.lead, .supporting, .neighborhood, .equal].contains(role)
        var h: CGFloat = p.isResourcePanel ? 36 : 0
        if hasPhoto { h += colWidth * 0.66 + 44 }
        h += 28
        let titleChars = CGFloat(p.title.count)
        let titleScale: CGFloat = role == .lead ? 14 : role == .spine ? 15 : 11
        h += ceil(titleChars / max(12, colWidth / titleScale)) * (role == .lead ? 40 : 30) + 12
        if let d = p.deck { h += ceil(CGFloat(d.count) / max(20, colWidth / 8.5)) * 22 }
        if role == .lead { h += ceil(CGFloat(p.firstParagraph.count) / max(24, colWidth / 8.5)) * 24 + 16 }
        if !p.factsLine.isEmpty { h += 28 }
        if role == .brief || role == .ledger { h += 32 }
        return h
    }

    public static func layout(_ posts: [StudyPost], engine: StudyLayoutEngine, pageWidth: CGFloat) -> [StudyBand] {
        let ordered = posts.sorted { $0.priority > $1.priority }
        let rankMap = Dictionary(uniqueKeysWithValues: ordered.enumerated().map { ($1.id, $0) })
        func makeCell(_ p: StudyPost, _ role: StudyCellRole) -> StudyCell {
            StudyCell(id: p.id, role: role, hasImage: p.hasMedia, rank: rankMap[p.id] ?? 0)
        }

        switch engine {
        case .equal:
            return stride(from: 0, to: ordered.count, by: 3).map { i in
                let slice = Array(ordered[i..<min(i + 3, ordered.count)])
                return .equal(id: "eq-\(i)", cells: slice.map { makeCell($0, .equal) })
            }

        case .study:
            var bands: [StudyBand] = []
            let leadSlice = Array(ordered.prefix(6))
            if !leadSlice.isEmpty {
                bands.append(.lead(
                    id: "lead",
                    label: "The week in Minnesota",
                    lead: leadSlice.prefix(1).map { makeCell($0, .lead) },
                    supporting: leadSlice.dropFirst(1).prefix(2).map { makeCell($0, .supporting) },
                    briefs: leadSlice.dropFirst(3).map { makeCell($0, .brief) }
                ))
            }
            let around = Array(ordered.dropFirst(6).prefix(9))
            if !around.isEmpty {
                let rows = stride(from: 0, to: around.count, by: 3).map { i in
                    Array(around[i..<min(i + 3, around.count)]).map { makeCell($0, .neighborhood) }
                }
                bands.append(.trios(id: "around", label: "Around the neighborhood", rows: rows))
            }
            let ledger = Array(ordered.dropFirst(15))
            if !ledger.isEmpty {
                bands.append(.ledger(id: "ledger", label: "Help & ways to take part", cells: ledger.map { makeCell($0, .ledger) }))
            }
            return bands

        case .balanced, .columns:
            var bands: [StudyBand] = []
            let leadSlice = Array(ordered.prefix(6))
            bands.append(.lead(
                id: "lead",
                label: "The week in Minnesota",
                lead: leadSlice.prefix(1).map { makeCell($0, .lead) },
                supporting: leadSlice.dropFirst(1).prefix(2).map { makeCell($0, .supporting) },
                briefs: leadSlice.dropFirst(3).map { makeCell($0, .brief) }
            ))
            let rest = Array(ordered.dropFirst(6))
            let aroundCols = pageWidth >= 900 ? 3 : (pageWidth >= 600 ? 2 : 1)
            let ledgerCols = pageWidth >= 600 ? 2 : 1
            let aroundPosts = Array(rest.prefix(9))
            let ledgerPosts = Array(rest.dropFirst(9))

            if engine == .columns {
                bands.append(.fittedColumns(id: "cols-around", label: "Around the neighborhood", columns: splitIntoColumns(aroundPosts, cols: aroundCols, role: .neighborhood, makeCell: makeCell, pageWidth: pageWidth)))
                if !ledgerPosts.isEmpty {
                    bands.append(.fittedColumns(id: "cols-ledger", label: "Help & ways to take part", columns: splitIntoColumns(ledgerPosts, cols: ledgerCols, role: .ledger, makeCell: makeCell, pageWidth: pageWidth)))
                }
            } else {
                // Balanced rows: pair photo posts with stacked text posts when heights align
                bands.append(.fittedRows(id: "bal-around", label: "Around the neighborhood", isLedger: false, cols: aroundCols, rows: packBalancedRows(aroundPosts, cols: aroundCols, role: .neighborhood, makeCell: makeCell)))
                if !ledgerPosts.isEmpty {
                    bands.append(.fittedRows(id: "bal-ledger", label: "Help & ways to take part", isLedger: true, cols: ledgerCols, rows: packBalancedRows(ledgerPosts, cols: ledgerCols, role: .ledger, makeCell: makeCell)))
                }
            }
            return bands

        case .spine, .packages, .front:
            let helpTypes: Set<StudyPostType> = [.aid, .need, .action, .business]
            let help = ordered.filter { helpTypes.contains($0.type) }
            var main = ordered.filter { !helpTypes.contains($0.type) }
            var bands: [StudyBand] = []

            if engine == .packages {
                if let top = main.first {
                    main.removeFirst()
                    let topRows = buildSpineRows([top], featureFirst: true, makeCell: makeCell).rows
                    for (idx, r) in topRows.enumerated() {
                        bands.append(.spineRow(id: "pkg-top-\(idx)", row: r))
                    }
                }
                let topics: [(slug: String, label: String, sub: String)] = [
                    ("community", "Community", "People and projects around the Twin Cities"),
                    ("housing", "Housing", "Repairs, rent, and records"),
                    ("food", "Food", "Meals, pantries, and harvests"),
                    ("events", "Events", "Coming up this week"),
                    ("transportation", "Getting around", "Benches, bikes, and crossings"),
                ]
                var assigned: [String: [StudyPost]] = [:]
                for p in main {
                    let slug = topics.first { p.tags.contains($0.slug) }?.slug ?? "community"
                    assigned[slug, default: []].append(p)
                }
                for t in topics {
                    guard let group = assigned[t.slug], !group.isEmpty else { continue }
                    let built = buildSpineRows(group, featureFirst: false, makeCell: makeCell)
                    let tailCols = built.leftover.isEmpty ? [] : [built.leftover.map { makeCell($0, .item) }]
                    bands.append(.package(id: "pkg-\(t.slug)", label: t.label, sublabel: t.sub, isTinted: false, rows: built.rows, tail: tailCols))
                }
            } else {
                if engine == .front {
                    let frontSlice = Array(main.prefix(6))
                    main = Array(main.dropFirst(frontSlice.count))
                    if !frontSlice.isEmpty {
                        bands.append(.lead(
                            id: "front-lead",
                            label: "The week in Minnesota",
                            lead: frontSlice.prefix(1).map { makeCell($0, .lead) },
                            supporting: frontSlice.dropFirst(1).prefix(2).map { makeCell($0, .supporting) },
                            briefs: frontSlice.dropFirst(3).map { makeCell($0, .brief) }
                        ))
                    }
                }
                let built = buildSpineRows(main, featureFirst: engine == .spine, makeCell: makeCell)
                for (idx, r) in built.rows.enumerated() {
                    bands.append(.spineRow(id: "spine-\(idx)", row: r))
                }
                if !built.leftover.isEmpty {
                    bands.append(.package(id: "pkg-also", label: "Also this week", sublabel: "Short notes from around the Twin Cities", isTinted: false, rows: [], tail: [built.leftover.map { makeCell($0, .item) }]))
                }
            }

            if !help.isEmpty {
                let built = buildSpineRows(help, featureFirst: false, makeCell: makeCell)
                let tailCols = built.leftover.isEmpty ? [] : [built.leftover.map { makeCell($0, .item) }]
                bands.append(.package(id: "pkg-help", label: "Help & ways to take part", sublabel: "Clinics, shifts, and sign-ups", isTinted: true, rows: built.rows, tail: tailCols))
            }
            return bands
        }
    }

    private static func splitIntoColumns(_ posts: [StudyPost], cols: Int, role: StudyCellRole, makeCell: (StudyPost, StudyCellRole) -> StudyCell, pageWidth: CGFloat) -> [[StudyCell]] {
        guard cols > 1 else { return [posts.map { makeCell($0, role) }] }
        let colW = max(180, (pageWidth - CGFloat(cols - 1) * 32) / CGFloat(cols))
        var buckets: [[StudyCell]] = Array(repeating: [], count: cols)
        var heights: [CGFloat] = Array(repeating: 0, count: cols)
        for p in posts {
            let idx = heights.enumerated().min(by: { $0.element < $1.element })?.offset ?? 0
            buckets[idx].append(makeCell(p, role))
            heights[idx] += approxHeight(p, role: role, colWidth: colW) + 26
        }
        return buckets.filter { !$0.isEmpty }
    }

    private static func packBalancedRows(_ posts: [StudyPost], cols: Int, role: StudyCellRole, makeCell: (StudyPost, StudyCellRole) -> StudyCell) -> [[[StudyCell]]] {
        var queue = posts
        var rows: [[[StudyCell]]] = []
        while !queue.isEmpty {
            var row: [[StudyCell]] = []
            let hasPhotoInRow = queue.prefix(cols).contains { $0.hasMedia }
            for _ in 0..<cols {
                guard !queue.isEmpty else { break }
                let first = queue.removeFirst()
                if hasPhotoInRow && !first.hasMedia && cols > 1, let nextIdx = queue.firstIndex(where: { !$0.hasMedia }) {
                    let second = queue.remove(at: nextIdx)
                    row.append([makeCell(first, role), makeCell(second, role)])
                } else {
                    row.append([makeCell(first, role)])
                }
            }
            rows.append(row)
        }
        return rows
    }

    private static func buildSpineRows(_ posts: [StudyPost], featureFirst: Bool, makeCell: (StudyPost, StudyCellRole) -> StudyCell) -> (rows: [StudySpineRow], leftover: [StudyPost]) {
        var anchors = posts.filter { $0.weight != .light || $0.hasMedia }
        var lights = posts.filter { p in !anchors.contains(where: { $0.id == p.id }) }
        if anchors.isEmpty, let first = lights.first {
            anchors.append(first)
            lights.removeFirst()
        }
        var rows: [StudySpineRow] = []
        while !anchors.isEmpty {
            let a = anchors.removeFirst()
            if a.hasMedia && featureFirst && rows.isEmpty {
                let take = Array(lights.prefix(2))
                lights.removeFirst(take.count)
                rows.append(StudySpineRow(isFeature: true, anchor: makeCell(a, .spine), second: nil, list: take.map { makeCell($0, .item) }))
                continue
            }
            var second: StudyPost? = nil
            if !a.hasMedia {
                if let idx = anchors.firstIndex(where: { !$0.hasMedia }) {
                    second = anchors.remove(at: idx)
                } else if lights.count > 1 {
                    second = lights.removeFirst()
                }
            }
            let takeCount = min(3, lights.count)
            let take = Array(lights.prefix(takeCount))
            lights.removeFirst(takeCount)
            let isFeat = a.hasMedia && take.isEmpty && a.weight != .light
            rows.append(StudySpineRow(isFeature: isFeat, anchor: makeCell(a, .spine), second: second.map { makeCell($0, .second) }, list: take.map { makeCell($0, .item) }))
        }
        return (rows, lights)
    }
}
