import Foundation

public enum PrismBoardArchetype: String, Sendable {
    case broadsheet, frontpage, reading, comparison, numbers, study, audio, tools, notes, phone
}

public struct PrismTemplateBoardSpec: Identifiable, Hashable, Sendable {
    public let id: String
    public let slug: String
    public let section: String
    public let name: String
    public let blurb: String
    public let archetype: PrismBoardArchetype
    public let k1: String
    public let k2: String
    public let k3: String
    public let h1: String
    public let h2: String
    public let h3: String
    public let h4: String
    public let d1: String
    public let d2: String
    public let m1: String
    public let m2: String
    public let m3: String
    public let m4: String
}

public enum PrismTemplateCatalog {
    public static let sections: [String] = ["News", "Reading", "Numbers", "Study", "Audio", "Tools", "Notes", "Phone"]

    public static let allBoards: [PrismTemplateBoardSpec] = [
        PrismTemplateBoardSpec(
            id: "news", slug: "template-news", section: "News",
            name: "News", blurb: "A news topic page with a grid of story cards", archetype: .broadsheet,
            k1: "POPULAR", k2: "FOR YOU", k3: "TECHNOLOGY",
            h1: "Sample County Mails Thousands of Delayed Placeholder Registrations", h2: "Mockrosoft Repackages Its Assistant as an Enterprise Stub", h3: "Appeals Court Upholds Ruling in Example v. Fixture Labs", h4: "Stub Bureau Portal Breach Exposes Synthetic Records",
            d1: "A fixture error in a third-party update left counties rushing to clear a backlog before the synthetic deadline.", d2: "The relaunch is designed to turn free users into paid seats and test whether demand for placeholder com…",
            m1: "14", m2: "+18%", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "broadsheet", slug: "template-broadsheet", section: "News",
            name: "Broadsheet", blurb: "A public newspaper front page, sections, and articles", archetype: .broadsheet,
            k1: "COMMUNITY", k2: "PUBLIC LIFE", k3: "NEIGHBOR TO NEIGHBOR",
            h1: "Minnesota, Together.", h2: "The Neighbors Who Keep Showing Up, One Grocery Box at a Time", h3: "Three Libraries Test Later Weeknight Hours", h4: "A Block Club’s Tool Library Makes Repairs a Shared Affair",
            d1: "The sample pilot adds evening study, computer, and meeting-room access at three neighborhood branches through Decembe…", d2: "A shared garage of tools helps renters and homeowners finish small repairs while trading practical know…",
            m1: "50%", m2: "400", m3: "500", m4: "600"
        ),
        PrismTemplateBoardSpec(
            id: "broadsheet-by-time", slug: "template-broadsheet-by-time", section: "News",
            name: "Broadsheet by time", blurb: "The broadsheet fitted to 1, 3 or 10 minutes; stories open in place", archetype: .broadsheet,
            k1: "1 MIN", k2: "3 MIN", k3: "10 MIN",
            h1: "Front page by time", h2: "Reading time", h3: "Show less", h4: "Geist Mono",
            d1: "titleLead", d2: "Front page by time",
            m1: "3", m2: "400", m3: "500", m4: "600"
        ),
        PrismTemplateBoardSpec(
            id: "front-page", slug: "template-front-page", section: "News",
            name: "Front page", blurb: "A front page of briefs; each slot’s size sets how much it says", archetype: .frontpage,
            k1: "TRANSIT", k2: "SCHOOLS", k3: "FOOD",
            h1: "Larkfield’s ferry is back, and the fare is staying put", h2: "Later school start wins a first vote, with buses still the catch", h3: "Night market vendors get one permit instead of three", h4: "Branch libraries add Sunday hours",
            d1: "The Mathilde went back on the water after eleven weeks of hull repairs, and the board kept the $4 fare until it votes…", d2: "The school board backed an 8:40 first bell; drivers say two routes can’t make it without a third bus.",
            m1: "1200", m2: "900", m3: "390", m4: "8:40"
        ),
        PrismTemplateBoardSpec(
            id: "story-front", slug: "template-story-front", section: "News",
            name: "Story front", blurb: "A reader’s front page and library: briefs, rows, topics", archetype: .broadsheet,
            k1: "TRANSIT", k2: "SCHOOLS", k3: "FOOD",
            h1: "Larkfield’s ferry is back, and the fare is staying put", h2: "Later school start wins a first vote, with buses still the catch", h3: "Night market vendors get one permit instead of three", h4: "Branch libraries add Sunday hours",
            d1: "The Mathilde went back on the water after eleven weeks of hull repairs, and the board kept the $4 fare until it votes…", d2: "The school board backed an 8:40 first bell in a first reading; drivers say two routes can’t make it wit…",
            m1: "8:40", m2: "3 → 1", m3: "4", m4: "+4%"
        ),
        PrismTemplateBoardSpec(
            id: "news-reader", slug: "template-news-reader", section: "News",
            name: "News reader", blurb: "A news reader: a day’s stories, each opening in place into its evidence", archetype: .reading,
            k1: "MARA ELLISON", k2: "CHAIR, LARKHAVEN TRANSI…", k3: "PRESIDENT, TRANSIT WORK…",
            h1: "What changes", h2: "Who it affects", h3: "Transit board approves a year of free rides on the downtown loop", h4: "Alder Court tenants win a hearing on their three-week heating outage",
            d1: "Free for a year", d2: "A small loss",
            m1: "0 0 28 28", m2: "3", m3: "20", m4: "22"
        ),
        PrismTemplateBoardSpec(
            id: "news-columns", slug: "template-news-columns", section: "News",
            name: "News reader, in columns", blurb: "The news reader in three columns: stories, the story, its sources", archetype: .broadsheet,
            k1: "MARA ELLISON", k2: "CHAIR, LARKHAVEN TRANSI…", k3: "PRESIDENT, TRANSIT WORK…",
            h1: "What changes", h2: "Who it affects", h3: "Transit board approves a year of free rides on the downtown loop", h4: "Alder Court tenants win a hearing on their three-week heating outage",
            d1: "Free for a year", d2: "A small loss",
            m1: "0 0 28 28", m2: "3", m3: "20", m4: "22"
        ),
        PrismTemplateBoardSpec(
            id: "stories", slug: "template-stories", section: "News",
            name: "Vertical stories", blurb: "A paper’s vertical stories, and the day told one screen at a time", archetype: .frontpage,
            k1: "THIS MORNING", k2: "TRANSIT", k3: "TONIGHT",
            h1: "Four things before you head out.", h2: "The Fenwick Street bridge closes to cars at 9 tonight.", h3: "Buses 4 and 12 go by Mill Road until it reopens.", h4: "Walking and cycling stay open.",
            d1: "A bridge closes tonight, frost by dawn, a budget passed, and the market moves indoors.", d2: "Deck repairs run through Sunday evening.",
            m1: "14", m2: "+18%", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "live-blog", slug: "template-live-blog", section: "News",
            name: "Live blog", blurb: "Breaking news as it comes: posts newest first under what we know", archetype: .comparison,
            k1: "LIVE · WRENMOUTH", k2: "WHAT WE KNOW", k3: "ADD A POST",
            h1: "Water main breaks under Market Street", h2: "A main has broken under Market Street", h3: "Market Street closed from Tanner Lane to the quay", h4: "Low pressure east of the river",
            d1: "What we know", d2: "Add a post",
            m1: "14", m2: "+18%", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "examined-claim", slug: "template-examined-claim", section: "News",
            name: "Examined claim", blurb: "One claim examined: the story, its wiki entry, and who says what", archetype: .comparison,
            k1: "NEWS · HARBOR LEDGER", k2: "REFERENCE · BAYSIDE WIKI", k3: "HISTORY",
            h1: "Notice 1142: Harbor Street terminal closure", h2: "Harbor Street pier: underwater inspection", h3: "Ferry boardings by stop, 2025", h4: "Canal Row braces for the ferry crowd",
            d1: "Worn pilings under the pier shut Bayside’s busiest terminal from November 3. Boats call at Canal Row instead.", d2: "A timber pier at the foot of Harbor Street, home to Bayside’s busiest ferry terminal.",
            m1: "14", m2: "+18%", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "two-accounts", slug: "template-two-accounts", section: "News",
            name: "Two accounts", blurb: "Two sources on one event, side by side, and what each rests on", archetype: .comparison,
            k1: "TWO ACCOUNTS · OSTMERE", k2: "ENTRY 14", k3: "THE APPROACH",
            h1: "The Linnet at the north breakwater", h2: "The two accounts, point by point", h3: "Harbor office", h4: "Incident notice, Nov 2",
            d1: "The evening ferry from Corran struck the harbor wall on November 1. The harbor office and the Ostmere Ledger tell it…", d2: "The two accounts, point by point",
            m1: "14", m2: "+18%", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "where-sources-stand", slug: "template-where-sources-stand", section: "News",
            name: "Where sources stand", blurb: "One contested claim, a sentence per row: where each source stands", archetype: .comparison,
            k1: "NORTHMERE · TRAFFIC", k2: "WHERE THE SOURCES STAND…", k3: "CLOSING WEIR LANE MADE…",
            h1: "Closing Weir Lane made it quieter without moving the traffic elsewhere", h2: "Weir Lane: six months on", h3: "What we counted", h4: "Traffic around a closed street: Weir Lane, May to September 2026",
            d1: "All four sources agree the lane is quieter. They split on where its traffic went and on what the people who live on i…", d2: "Where the sources stand on each sentence",
            m1: "14", m2: "+18%", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "debate", slug: "template-debate", section: "News",
            name: "Debate", blurb: "Two op-eds, point by point: each writer’s stance and own words", archetype: .comparison,
            k1: "OPINION · HALDEN COURIER", k2: "THE TWO OP-EDS, POINT B…", k3: "SHOULD FERRY STREET STA…",
            h1: "Should Ferry Street stay closed to cars?", h2: "The trial brought more customers to Ferry Street’s shops.", h3: "The street was safer with no cars on it.", h4: "People who can’t walk far can still reach every shop.",
            d1: "Halden closed its main street to cars for a four-month trial. The council votes on November 18. Two op-eds, point by…", d2: "My till says yes, and so do my neighbors’.",
            m1: "14", m2: "+18%", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "timelines", slug: "template-timelines", section: "News",
            name: "Timelines", blurb: "One running story in time: the week’s shape, then its dispatches", archetype: .comparison,
            k1: "RUNNING STORY", k2: "REGIONAL WEATHER OFFICE", k3: "COUNTY RIVER GAUGE",
            h1: "High water on the Sable", h2: "Nov 5, 7:40 AM", h3: "Dispatches", h4: "Running story",
            d1: "A week of the river at Larkfield, from the first rain to the crest.", d2: "Nov 5, 7:40 AM",
            m1: "14", m2: "+18%", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "entity-index", slug: "template-entity-index", section: "News",
            name: "Entity index", blurb: "An index of names in columns, each opening the passages that name it", archetype: .tools,
            k1: "THE WRENFIELD LEDGER ·…", k2: "ALL", k3: "PEOPLE",
            h1: "Index of names", h2: "Rowing Club wins its first regatta", h3: "The ferry slip reopens after six weeks", h4: "Harvest Market moves to the Commons",
            d1: "Phone book", d2: "Two panes",
            m1: "1 / -1", m2: "+18%", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "article", slug: "template-article", section: "Reading",
            name: "Article", blurb: "One story as a newspaper article, its evidence beside it", archetype: .reading,
            k1: "HIGHLIGHTS", k2: "PERSPECTIVES", k3: "THE STORY SO FAR",
            h1: "Highlights", h2: "Perspectives", h3: "The story so far", h4: "Quick questions",
            d1: "Route 1 riders pay nothing from January 5. A state grant covers the lost fares for a year; nobody has said who pays f…", d2: "Summary",
            m1: "400", m2: "500", m3: "600", m4: "700"
        ),
        PrismTemplateBoardSpec(
            id: "long-read", slug: "template-long-read", section: "Reading",
            name: "Long read", blurb: "A long read: sections at their first paragraph, notes in the margin", archetype: .reading,
            k1: "THE HEAT WALKS · PART 3…", k2: "OPENING", k3: "IN SHORT",
            h1: "Shade is a route, not a tree", h2: "The exposed mile", h3: "A measurement people can feel", h4: "Design from the gaps",
            d1: "A made-up walk audit shows why a comfortable block depends less on one landmark tree than on an unbroken run of small…", d2: "A route that looks short on a map can be the longest walk in town on a hot afternoon.",
            m1: "2.3", m2: "14", m3: "3% → 12%", m4: "3"
        ),
        PrismTemplateBoardSpec(
            id: "explainer", slug: "template-explainer", section: "Reading",
            name: "Explainer", blurb: "One topic at your depth: each section at its point, questions answered", archetype: .reading,
            k1: "EXPLAINER · SAMPLETON W…", k2: "NEW TO THIS", k3: "FOLLOWING ALONG",
            h1: "How your water rate is set", h2: "What the rate pays for", h3: "It starts as a budget", h4: "Each kind of customer gets a share",
            d1: "From the utility’s budget to the number on your bill, in six steps.", d2: "Most of your water bill pays for pipes, not water.",
            m1: "14", m2: "+18%", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "letter", slug: "template-letter", section: "Reading",
            name: "A letter", blurb: "A quiet page: a short story, then a letter from the desk", archetype: .reading,
            k1: "TRANSIT", k2: "AFTER AN ARTICLE", k3: "ALONE",
            h1: "The Mathilde is back on the water", h2: "After an article", h3: "A letter from the river desk", h4: "Ines Varga",
            d1: "Larkfield’s ferry made its first crossing in eleven weeks on Wednesday. The fare stays where it is, for now.", d2: "After an article",
            m1: "14", m2: "+18%", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "chapter-book", slug: "template-chapter-book", section: "Reading",
            name: "Chapter book", blurb: "A book in chapters, each on its own page color", archetype: .reading,
            k1: "A KEEPER’S NOTEBOOK", k2: "FOREWORD", k3: "AFTERWORD",
            h1: "A Year at Sample Point", h2: "Spring", h3: "Summer", h4: "Autumn",
            d1: "Four seasons at a small light on a made-up coast, one chapter each.", d2: "The ice goes out, and the road opens again.",
            m1: "14", m2: "+18%", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "annotated-essay", slug: "template-annotated-essay", section: "Reading",
            name: "Annotated essay", blurb: "One essay whose margin holds its notes, glosses and figures", archetype: .reading,
            k1: "ESSAY", k2: "PLACEHOLDER FIELD BOOKS…", k3: "SAMPLE HARBOR MASTER’S…",
            h1: "The chart that was wrong in the right places", h2: "A chart in a drawer", h3: "How a bay was measured", h4: "Where she put the error",
            d1: "An 1871 survey of Sample Bay put the channel a boat’s length off, and no ship that sailed by it ran aground. On choos…", d2: "The bay, its archive and everyone in this essay are made up. The survey methods are real.",
            m1: "1,412", m2: "3", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "focus-reading", slug: "template-focus-reading", section: "Reading",
            name: "Focus reading", blurb: "One long essay on a bare page; text off the reading line softens", archetype: .reading,
            k1: "FOCUS BLUR", k2: "ABOUT FOCUS BLUR", k3: "OFF WHILE YOUR SYSTEM R…",
            h1: "The climb", h2: "The notebook", h3: "Why it keeps going", h4: "When it stopped",
            d1: "Focus blur", d2: "About focus blur",
            m1: "14", m2: "+18%", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "highlights", slug: "template-highlights", section: "Reading",
            name: "Highlight and keep", blurb: "Read with a marker: mark words, and keep the marks beside the text", archetype: .tools,
            k1: "THE SHED THAT LENDS DRI…", k2: "INES PLACEHOLDER", k3: "HOW LENDING WORKS",
            h1: "The shed that lends drills", h2: "Ines Placeholder", h3: "How lending works", h4: "What breaks",
            d1: "A tool library on Sample Street has lent the same 400 tools for eleven years. Almost nothing has gone missing.", d2: "The shed that lends drills",
            m1: "14", m2: "+18%", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "clippings", slug: "template-clippings", section: "Reading",
            name: "Clippings", blurb: "A long report beside the clips and notes you kept from it", archetype: .tools,
            k1: "N MORE WORDS", k2: "PUBLIC REPORT", k3: "STREET TREES AND SUMMER…",
            h1: "Street trees and summer heat", h2: "In brief", h3: "How the trees were counted", h4: "Where the shade is",
            d1: "Larchmere’s 2026 canopy survey: where the shade is, where it isn’t, and what it would take to close the gap.", d2: "N more words",
            m1: "14", m2: "+18%", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "reading-room", slug: "template-reading-room", section: "Reading",
            name: "Reading room", blurb: "A long document beside a rail that holds your section, whole", archetype: .tools,
            k1: "LEVELS ON THE MILL STRE…", k2: "READING KEYS", k3: "FLOOD WARDEN FIELD MANU…",
            h1: "Flood warden field manual", h2: "Your stretch", h3: "Before the season", h4: "Reading the Mill Street gauge",
            d1: "For volunteer wardens on the Ashby River between the Hollins weir and the Low Lane footbridge. Edition 4, spring 2026.", d2: "The Ashby rises about nine hours after heavy rain on the hills above Hollins. Rain in town matters less…",
            m1: "14", m2: "+18%", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "keyboard-reader", slug: "template-keyboard-reader", section: "Reading",
            name: "Keyboard reader", blurb: "A long nested policy read from the keys: move, fold, open, peek", archetype: .reading,
            k1: "SHOW SECTIONS ONLY", k2: "SHOW SECTIONS AND SUBSE…", k3: "SHOW EVERY CLAUSE",
            h1: "Lending and use policy", h2: "Reading keys", h3: "Show sections only", h4: "Show sections and subsections",
            d1: "Adopted by the library board on 4 March 2026. It replaces the 2019 policy.", d2: "Reading keys",
            m1: "3", m2: "2.3", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "read-aloud", slug: "template-read-aloud", section: "Reading",
            name: "Read aloud", blurb: "A short speech in a large teleprompter, for reading aloud", archetype: .reading,
            k1: "LINE", k2: "PHRASE", k3: "ARROWLEFT",
            h1: "Reopening the Calloway reading room", h2: "ArrowLeft", h3: "ArrowRight", h4: "Read aloud context notes",
            d1: "ArrowLeft", d2: "ArrowRight",
            m1: "14", m2: "+18%", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "story-so-far", slug: "template-story-so-far", section: "Reading",
            name: "The story so far", blurb: "An article that ends in the story so far, each line backed", archetype: .reading,
            k1: "TRANSPORT", k2: "STILL OPEN", k3: "CALDER STREET BRIDGE",
            h1: "The Calder Street bridge stays shut into the new year", h2: "Changed · Nov 4", h3: "Calder Street bridge", h4: "The story so far context notes",
            d1: "A late part pushes the reopening of Larkfield’s busiest crossing back by five weeks.", d2: "The sources don’t say what the repair will cost.",
            m1: "14", m2: "+18%", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "biography", slug: "template-biography", section: "Reading",
            name: "Biography", blurb: "A life in dated passages under a lifeline that follows the reading", archetype: .reading,
            k1: "GULL HARBOR LIVES", k2: "TERN ISLAND", k3: "GULL HARBOR",
            h1: "Hester Kallio, 94, the pilot who knew every rock", h2: "Tern Island", h3: "The mainland", h4: "The Marigold",
            d1: "She ran the Gull Harbor ferry for twenty-nine years, then the harbor itself, and has written down the tide every morn…", d2: "Gull Harbor lives",
            m1: "14", m2: "+18%", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "data-report", slug: "template-data-report", section: "Numbers",
            name: "Data report", blurb: "A field report whose sentences light the figures they name", archetype: .numbers,
            k1: "SUMMARY", k2: "SEGMENT MEASUREMENTS", k3: "PRIORITY READING",
            h1: "Shade Route Field Audit", h2: "Corridor dataset", h3: "Methodology", h4: "Definitions and limitations",
            d1: "Midday exposure along the 2.3-kilometre pedestrian corridor between North Library and the Eighth Street clinic.", d2: "Threshold",
            m1: "1:30", m2: "2.3", m3: "41", m4: "7.8"
        ),
        PrismTemplateBoardSpec(
            id: "what-changed", slug: "template-what-changed", section: "Numbers",
            name: "What changed", blurb: "A change a year on: what got better, what got worse, what’s unknown", archetype: .numbers,
            k1: "ONE YEAR ON", k2: "REACH", k3: "WAITING",
            h1: "What changed when Larkfield redrew its buses", h2: "What got better", h3: "What got worse", h4: "Too soon to say",
            d1: "Fourteen straight routes replaced twenty-two winding ones. More people ride and waits are shorter; some people walk f…", d2: "One year on",
            m1: "31", m2: "2024", m3: "58", m4: "2025"
        ),
        PrismTemplateBoardSpec(
            id: "the-numbers", slug: "template-the-numbers", section: "Numbers",
            name: "The numbers", blurb: "A town’s year in figures; sentences light the bars they name", archetype: .numbers,
            k1: "THE YEAR IN FIGURES", k2: "LOANS", k3: "SPENT",
            h1: "Alder Bend’s 2025, in numbers", h2: "Books lent", h3: "Money spent", h4: "Buses on time",
            d1: "Three things the town counted closely this year: books lent, money spent, buses on time.", d2: "Library loans by month",
            m1: "$0.4M", m2: "$400K", m3: "5.0K", m4: "2024"
        ),
        PrismTemplateBoardSpec(
            id: "financials", slug: "template-financials", section: "Numbers",
            name: "Financials", blurb: "A company’s money: runway, where costs flow, the monthly statement", archetype: .numbers,
            k1: "ALL COHORTS", k2: "PAID BACK", k3: "COSTS TO SERVE",
            h1: "Coming in", h2: "Going out", h3: "Catch decisions before the vote", h4: "Back every claim with a link",
            d1: "Updates launched", d2: "Workspaces",
            m1: "10%", m2: "4 3", m3: "5 4", m4: "50%"
        ),
        PrismTemplateBoardSpec(
            id: "cohorts", slug: "template-cohorts", section: "Numbers",
            name: "Cohorts", blurb: "Readers by the month they joined: retention and payback", archetype: .numbers,
            k1: "ALL COHORTS", k2: "PAID BACK", k3: "COSTS TO SERVE",
            h1: "Coming in", h2: "Going out", h3: "Catch decisions before the vote", h4: "Back every claim with a link",
            d1: "Updates launched", d2: "Workspaces",
            m1: "10%", m2: "4 3", m3: "5 4", m4: "50%"
        ),
        PrismTemplateBoardSpec(
            id: "guess-the-numbers", slug: "template-guess-the-numbers", section: "Numbers",
            name: "Guess the numbers", blurb: "A run of guesses about one river, then how close you were", archetype: .numbers,
            k1: "KILOMETRES, SOURCE TO S…", k2: "BRIDGES OVER THE RIVER", k3: "SHARE OF THE TOWN’S WAT…",
            h1: "The Ostry, in five numbers", h2: "How long is the Ostry, from its spring under the pass to the sea?", h3: "How many bridges cross it?", h4: "How much of Kellen Ford’s tap water comes from the river?",
            d1: "The river that runs through Kellen Ford, from the pass to the sea. Guess each figure before you see it.", d2: "Start over",
            m1: "14", m2: "+18%", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "study-guide", slug: "template-study-guide", section: "Study",
            name: "Study guide", blurb: "Where a student is in a unit: lessons, what’s due, links to cards and log", archetype: .study,
            k1: "BEHAVIOR", k2: "SENSES", k3: "WEATHER",
            h1: "The lumen moth migration", h2: "Leaving the valley", h3: "Steering by lichen glow", h4: "The two still nights",
            d1: "Why a small moth crosses a cold mountain pass in the dark, and how anyone counts it.", d2: "Where the moths go each autumn, and the route over the pass.",
            m1: "2026-11-06", m2: "2026-11-09", m3: "2026-11-12", m4: "2026-10-12"
        ),
        PrismTemplateBoardSpec(
            id: "study-lesson", slug: "template-study-lesson", section: "Study",
            name: "Study lesson", blurb: "One lesson as a reading page: a guess first, then the next lesson", archetype: .study,
            k1: "BEHAVIOR", k2: "SENSES", k3: "WEATHER",
            h1: "The lumen moth migration", h2: "Leaving the valley", h3: "Steering by lichen glow", h4: "The two still nights",
            d1: "Why a small moth crosses a cold mountain pass in the dark, and how anyone counts it.", d2: "Where the moths go each autumn, and the route over the pass.",
            m1: "2026-11-06", m2: "2026-11-09", m3: "2026-11-12", m4: "2026-10-12"
        ),
        PrismTemplateBoardSpec(
            id: "flashcards", slug: "template-flashcards", section: "Study",
            name: "Flashcards", blurb: "One deck of study cards, the page made for working it", archetype: .study,
            k1: "STUDY DECK", k2: "CARD 4 OF 18", k3: "COLOR SCIENCE",
            h1: "Spaced-repetition study deck", h2: "What distinguishes OKLCH from HSL?", h3: "Why does Paperclip isolate style cascades?", h4: "How does surfaces.block remap form fields?",
            d1: "Front and back cards with confidence ratings, daily streak tracking, and keyboard shortcuts.", d2: "Perceptual lightness stays uniform across hues so contrast targets hold mathematically.",
            m1: "18", m2: "84%", m3: "6d", m4: "4/18"
        ),
        PrismTemplateBoardSpec(
            id: "practice-log", slug: "template-practice-log", section: "Study",
            name: "Practice log", blurb: "A student’s study log: the term in weeks, the month large, the notes", archetype: .study,
            k1: "DAYS LOGGED", k2: "LONGEST RUN", k3: "THE TERM SO FAR",
            h1: "The term so far", h2: "Study days this term", h3: "First week. Read the unit 1 overview twice and still mixed up scree…", h4: "Long one in the library. The field notes template is easier once yo…",
            d1: "The term so far", d2: "Study days this term",
            m1: "2026-08", m2: "2026-11", m3: "2026-08-10", m4: "2026-08-11"
        ),
        PrismTemplateBoardSpec(
            id: "podcasts", slug: "template-podcasts", section: "Audio",
            name: "Podcasts", blurb: "A catalog of podcasts to browse", archetype: .audio,
            k1: "HOST", k2: "GUEST", k3: "SEARCH",
            h1: "Week of Aug 17, 2026 to Aug 21, 2026", h2: "Week of Aug 10, 2026 to Aug 16, 2026", h3: "Week of Aug 3, 2026 to Aug 9, 2026", h4: "Podcasts context notes",
            d1: "Search podcasts and episodes", d2: "Top podcasts",
            m1: "14", m2: "+18%", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "podcast-show", slug: "template-podcast-show", section: "Audio",
            name: "Podcast show", blurb: "One show: its art, hosts, topics, and episodes", archetype: .audio,
            k1: "HOST", k2: "GUEST", k3: "EPISODES",
            h1: "Week of Aug 17, 2026 to Aug 21, 2026", h2: "Week of Aug 10, 2026 to Aug 16, 2026", h3: "Week of Aug 3, 2026 to Aug 9, 2026", h4: "Podcast show context notes",
            d1: "Placeholder Economics Radio", d2: "Report an issue",
            m1: "14", m2: "+18%", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "mentions", slug: "template-mentions", section: "Audio",
            name: "Mentions", blurb: "Where a film is mentioned across podcasts", archetype: .audio,
            k1: "HOST", k2: "GUEST", k3: "MENTIONS",
            h1: "Week of Aug 17, 2026 to Aug 21, 2026", h2: "Week of Aug 10, 2026 to Aug 16, 2026", h3: "Week of Aug 3, 2026 to Aug 9, 2026", h4: "Mentions context notes",
            d1: "The Paper Lantern", d2: "Report an issue",
            m1: "12m", m2: "75k", m3: "15k", m4: "6.4k"
        ),
        PrismTemplateBoardSpec(
            id: "research-desk", slug: "template-research-desk", section: "Tools",
            name: "Research desk", blurb: "A source, your clips and a chat, with keys for everything", archetype: .tools,
            k1: "ASK ABOUT THE REVIEW", k2: "CLEAR THE PICKED ROUTES", k3: "SEARCH COMMANDS",
            h1: "Night buses in Port Ellery: a first-year review", h2: "What the review asked", h3: "Riders", h4: "Late buses",
            d1: "Six routes, one year, and a gap between 1 and 3 a.m. that no route covers.", d2: "The council asked one question: did the night routes reach the people who work late?",
            m1: "3", m2: "4", m3: "5", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "code-docs", slug: "template-code-docs", section: "Tools",
            name: "Code docs", blurb: "A library’s guide as a ruled document: code, contents, keys", archetype: .tools,
            k1: "GUIDES", k2: "ON THIS PAGE", k3: "STRUCTURE",
            h1: "Retries and backoff", h2: "Set a retry policy", h3: "Options", h4: "How the wait grows",
            d1: "On this page", d2: "Structure",
            m1: "5m", m2: "3", m3: "2.3", m4: "01"
        ),
        PrismTemplateBoardSpec(
            id: "vault", slug: "template-vault", section: "Tools",
            name: "Vault", blurb: "Two years of notes as a graph of typed links, with each note’s links", archetype: .tools,
            k1: "MENTIONS", k2: "PART OF", k3: "CITES",
            h1: "Mentioned in", h2: "Followed by", h3: "Contradicts", h4: "Contradicted by",
            d1: "Mentioned in", d2: "Followed by",
            m1: "2024-11-06", m2: "2024-11-07", m3: "2024-11-19", m4: "2024-12-02"
        ),
        PrismTemplateBoardSpec(
            id: "how-to", slug: "template-how-to", section: "Tools",
            name: "How-to", blurb: "A practical how-to: what it takes, every step at rest, questions", archetype: .tools,
            k1: "HOW-TO · SAMPLETON WATER", k2: "A BARREL", k3: "A DIVERTER KIT",
            h1: "Set up a rain barrel", h2: "Pick the downspout", h3: "Build a level base", h4: "Mark and cut the downspout",
            d1: "One barrel under one downspout. An afternoon’s work, and the city pays $40 of it back.", d2: "Time",
            m1: "$95", m2: "$40", m3: "1,300", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "persona", slug: "template-persona", section: "Tools",
            name: "Persona", blurb: "One persona from a segment and interviews: a poster or a week", archetype: .tools,
            k1: "ALL COHORTS", k2: "PAID BACK", k3: "COSTS TO SERVE",
            h1: "Coming in", h2: "Going out", h3: "Catch decisions before the vote", h4: "Back every claim with a link",
            d1: "Updates launched", d2: "Workspaces",
            m1: "10%", m2: "4 3", m3: "5 4", m4: "50%"
        ),
        PrismTemplateBoardSpec(
            id: "workspace", slug: "template-workspace", section: "Notes",
            name: "Workspace", blurb: "A notes frame: nav column, file tabs, a side pane and a peek", archetype: .notes,
            k1: "FILES", k2: "CALENDAR", k3: "TASKS",
            h1: "Pinned", h2: "Types", h3: "Tags", h4: "Links",
            d1: "Side pane", d2: "Linked from",
            m1: "14", m2: "+18%", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "editor", slug: "template-editor", section: "Notes",
            name: "Editor", blurb: "A Notion-style editor on Plate: blocks, / and @ menus, files that link", archetype: .notes,
            k1: "LINK TO A FILE", k2: "EMBED A FILE", k3: "BOLD",
            h1: "Blocks", h2: "Media and layout", h3: "Files", h4: "Studio notebook",
            d1: "Its title, in the line", d2: "The file itself, live, in this one",
            m1: "1.", m2: "4 / 3", m3: "50%", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "file-page", slug: "template-file-page", section: "Notes",
            name: "File page", blurb: "One file: its properties edited in place, its body and backlinks", archetype: .notes,
            k1: "GLAZE LEAD", k2: "KILN TECH", k3: "STANDARD",
            h1: "Celadon 3", h2: "Shino, carbon trap", h3: "Mira Okafor", h4: "Teo Lindqvist",
            d1: "A glaze we mix: what goes in, how it fires, how it came out.", d2: "Someone we work with.",
            m1: "2026-03-14", m2: "2026-02-02", m3: "2024-09-01", m4: "2025-01-15"
        ),
        PrismTemplateBoardSpec(
            id: "type-settings", slug: "template-type-settings", section: "Notes",
            name: "Type settings", blurb: "One user-made type: icon, properties, templates, layout, fields", archetype: .notes,
            k1: "ADD PROPERTY", k2: "UNTITLED TYPE", k3: "ICON AND COLOR",
            h1: "Add property", h2: "Untitled type", h3: "Icon and color", h4: "Shown beside every file of this type, and on its chip.",
            d1: "Add property", d2: "Untitled type",
            m1: "40%", m2: "30%", m3: "60%", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "tasks", slug: "template-tasks", section: "Notes",
            name: "Tasks", blurb: "Inbox, Today and Scheduled; tasks for people or agents, runs live", archetype: .notes,
            k1: "QUEUED", k2: "WORKING", k3: "NEEDS YOU",
            h1: "Read the question", h2: "Found two likely causes", h3: "Write a test into the question", h4: "Add a test plan",
            d1: "Two causes fit: a thick coat, or dust on the bisque. I’d add a test for each to your note.", d2: "Inbox is empty",
            m1: "14", m2: "+18%", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "calendar", slug: "template-calendar", section: "Notes",
            name: "Calendar", blurb: "Day notes and files by day: day, three days, month, a mini calendar", archetype: .notes,
            k1: "NEW", k2: "HAS A NOTE", k3: "DAYS WITH NOTES",
            h1: "Celadon 4", h2: "Shino 3", h3: "tile-shino.png", h4: "tile-ash.png",
            d1: "Has a note", d2: "Days with notes",
            m1: "14", m2: "+18%", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "links", slug: "template-links", section: "Notes",
            name: "Links", blurb: "A file with its backlinks and its own graph; every link opens", archetype: .notes,
            k1: "LINKS TO", k2: "EMBEDS", k3: "LINKED FROM",
            h1: "Linked from", h2: "Embedded in", h3: "Nothing links here yet.", h4: "Glaze book",
            d1: "Linked from", d2: "Embedded in",
            m1: "14", m2: "+18%", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "type-dashboard", slug: "template-type-dashboard", section: "Notes",
            name: "Type dashboard", blurb: "One type of file: stacks by stage and query, three views, filters", archetype: .notes,
            k1: "TITLE", k2: "UPDATED", k3: "CREATED",
            h1: "Keepers", h2: "Changed this week", h3: "Glaze recipe", h4: "Recently changed",
            d1: "Glaze recipe", d2: "Changed this week",
            m1: "14", m2: "+18%", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "tag-page", slug: "template-tag-page", section: "Notes",
            name: "Tag page", blurb: "One tag’s files in any view, and the tags that share them", archetype: .notes,
            k1: "TAG · #HOUSING", k2: "GUIDE", k3: "DATA",
            h1: "Housing & Tenant Rights", h2: "Tenant Letter Clinic Offers Help Organizing Repair Requests", h3: "A Reader’s Guide to Northside Housing Data", h4: "A Simple Record-Keeping Checklist for Renters",
            d1: "Every note, story, guide, and resource linked under #housing across the workspace.", d2: "Filtered by type, updated date, and source confidence.",
            m1: "14", m2: "6", m3: "3", m4: "92%"
        ),
        PrismTemplateBoardSpec(
            id: "query", slug: "template-query", section: "Notes",
            name: "Query", blurb: "Build a filter over every file, see the results, keep it as a query", archetype: .notes,
            k1: "RECIPES CHANGED THIS WE…", k2: "UNANSWERED QUESTIONS", k3: "ABOUT THE KILN",
            h1: "Recipes changed this week", h2: "Unanswered questions", h3: "About the kiln", h4: "New query",
            d1: "Recipes changed this week", d2: "Unanswered questions",
            m1: "14", m2: "+18%", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "reading", slug: "template-reading", section: "Notes",
            name: "Reading", blurb: "A PDF with highlights and notes beside it; a talk with timed notes", archetype: .notes,
            k1: "ADA PARK", k2: "JUN EXAMPLE", k3: "POTTER",
            h1: "Firing guide, section 4", h2: "Cooling, with the kiln tech", h3: "Source", h4: "Studio talk",
            d1: "So it’s the cooling, not the recipe. Check against load 14.", d2: "Does this hold for the shino too?",
            m1: "0 0", m2: "+18%", m3: "38", m4: "9:00"
        ),
        PrismTemplateBoardSpec(
            id: "phone", slug: "template-phone", section: "Phone",
            name: "Phone", blurb: "One local news app on a phone: feed, story, filters, ask", archetype: .phone,
            k1: "TRANSIT", k2: "LIBRARIES", k3: "UTILITIES",
            h1: "Council backs bus lanes on Mill Road after a two-hour hearing", h2: "East branch library opens on Sundays from January", h3: "Water bills rise 4 percent in July, the first rise since 2022", h4: "School board puts off its vote on later start times",
            d1: "The 5 to 2 vote paints the lanes by March. Shop owners asked for loading zones; staff will bring a plan in January.", d2: "Noon to five, paid for by moving two weekday evening hours.",
            m1: "3 / 2", m2: "+18%", m3: "38", m4: "9:00"
        )
    ]
}
