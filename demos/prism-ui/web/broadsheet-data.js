// 1:1 port of Prism UI's Broadsheet study data, height estimator, and all 7 layout engines
// (Study, Balanced rows, Column flow, Mock A: spine rows, Mock B: topic packages, Mock C: front page + rows, Equal cards).

export const EDITION = {
  title: 'Minnesota, Together.',
  date: 'Monday, September 14, 2026',
  place: 'Twin Cities · Vol. 1, No. 3',
};

export const CATEGORIES = [
  { slug: 'community', label: 'Community' },
  { slug: 'housing', label: 'Housing' },
  { slug: 'food', label: 'Food' },
  { slug: 'events', label: 'Events' },
  { slug: 'transportation', label: 'Getting Around' },
];

export const RESOURCE_TYPES = [
  { id: 'all', label: 'All resources' },
  { id: 'aid', label: 'Help & services' },
  { id: 'need', label: 'Volunteer needs' },
  { id: 'action', label: 'Actions' },
  { id: 'reference', label: 'Guides' },
  { id: 'business', label: 'Local services' },
];

export const LAYOUTS = [
  { id: 'study', label: 'Study (fixed slots)' },
  { id: 'balanced', label: 'Balanced rows' },
  { id: 'columns', label: 'Column flow' },
  { id: 'spine', label: 'Mock A: spine rows' },
  { id: 'packages', label: 'Mock B: topic packages' },
  { id: 'front', label: 'Mock C: front page, then rows' },
  { id: 'equal', label: 'Equal cards' },
];

export const FIXTURES = [
  { id: 'standard', label: 'Standard' },
  { id: 'long', label: 'Long titles' },
  { id: 'no-images', label: 'No images' },
];

const POSTS = [
  {
    id: 'neighbors-build-cold-weather-network',
    type: 'story',
    tags: ['community', 'housing'],
    weight: 'heavy',
    priority: 100,
    title: 'The Neighbors Who Keep Showing Up, One Grocery Box at a Time',
    body: 'The work begins with a folding table, a stack of boxes, and a list of neighbors. Before the first car leaves, volunteers check the route together: who needs a call, who has stairs, and who might welcome a few minutes of conversation.\n\nIn this fictional neighborhood network, residents take turns packing groceries and making a short delivery round. The same driver returns each week whenever possible, making the handoff a familiar part of the day.\n\nOrganizers keep the arrangement small enough to sustain. A backup driver covers missed shifts, and volunteers pass questions about food access or other support to people equipped to answer them.\n\nThis is sample reporting for a design prototype. The drawing stands in for a photograph; it does not depict the people or place described here.',
    meta: {
      kicker: 'Community',
      byline: 'By Mara Ellison',
      timestamp: 'Sep. 14, 2026',
      updated: 'Updated 8:30 a.m.',
      deck: 'A neighborhood delivery network pairs familiar faces with a dependable weekly route, bringing groceries and a little company to people who cannot easily get out.',
    },
    media: true,
    location: { city: 'Minneapolis' },
    source: { name: 'MN Together design fixture', attribution: 'Fictional example reporting' },
    link: { label: 'Read story' },
  },
  {
    id: 'library-night-hours',
    type: 'update',
    tags: ['community', 'education'],
    weight: 'medium',
    priority: 94,
    title: 'Three Libraries Test Later Weeknight Hours',
    body: 'A fictional pilot would keep three neighborhood library branches open until 9 p.m. on Tuesdays and Thursdays.\n\nThe example schedule is meant to show how a concise service update can appear beside a longer feature. It is not a current library announcement.',
    meta: {
      kicker: 'Public Life',
      byline: 'Staff report',
      timestamp: 'Sep. 13, 2026',
      deck: 'The sample pilot adds evening study, computer, and meeting-room access at three neighborhood branches through December.',
    },
    media: true,
    location: { city: 'Saint Paul' },
    source: { name: 'MN Together design fixture' },
    link: { label: 'Read update' },
  },
  {
    id: 'block-club-tool-library',
    type: 'story',
    tags: ['community', 'neighborhoods'],
    weight: 'medium',
    priority: 91,
    title: 'A Block Club’s Tool Library Makes Repairs a Shared Affair',
    body: 'A south Minneapolis block club has turned an unused garage into a fictional lending library for drills, ladders, garden tools, and basic repair kits.\n\nMembers pair each checkout with a short safety orientation. Monthly repair afternoons give new borrowers a chance to learn from neighbors with more experience.',
    meta: {
      kicker: 'Neighbor to Neighbor',
      byline: 'By Eliza North',
      timestamp: 'Sep. 12, 2026',
      deck: 'A shared garage of tools helps renters and homeowners finish small repairs while trading practical knowledge across generations.',
    },
    location: { city: 'Minneapolis' },
    source: { name: 'MN Together design fixture' },
    link: { label: 'Read story' },
  },
  {
    id: 'school-meal-map',
    type: 'reference',
    tags: ['resources', 'food'],
    weight: 'light',
    priority: 89,
    title: 'How to Read the Fall School-Meal Map',
    body: 'This sample explainer shows how families might compare hours, eligibility notes, and pickup instructions without losing important details.\n\nAll locations and schedules in this design study are fictional.',
    meta: {
      kicker: 'Explainer',
      byline: 'MN Together desk',
      timestamp: 'Sep. 12, 2026',
      deck: 'A plain-language guide to the fields families should check before choosing a meal site.',
    },
    source: { name: 'MN Together design fixture' },
    link: { label: 'Read guide' },
  },
  {
    id: 'river-cleanup-lessons',
    type: 'story',
    tags: ['environment', 'community'],
    weight: 'light',
    priority: 87,
    title: 'What the River Cleanup Crew Found After the Rain',
    body: 'A fictional volunteer crew sorted what it collected along a river path and found that the smallest debris was also the hardest to remove.\n\nThe group plans to use the findings to change where it places collection bags during future events.',
    meta: {
      kicker: 'Environment',
      byline: 'By Jonah Bell',
      timestamp: 'Sep. 11, 2026',
      deck: 'A volunteer team’s careful tally changed how it plans the next cleanup.',
    },
    location: { city: 'Saint Paul' },
    source: { name: 'MN Together design fixture' },
    link: { label: 'Read story' },
  },
  {
    id: 'weekend-community-notebook',
    type: 'update',
    tags: ['community', 'events'],
    weight: 'light',
    priority: 85,
    title: 'The Weekend Community Notebook',
    body: 'A compact collection of fictional neighborhood gatherings, public meetings, and volunteer sessions for testing a brief editorial format.\n\nThe entries demonstrate information hierarchy only and do not describe live events.',
    meta: { kicker: 'In Brief', byline: 'Staff report', timestamp: 'Sep. 11, 2026', deck: 'Five sample gatherings worth knowing about this weekend.' },
    source: { name: 'MN Together design fixture' },
    link: { label: 'Open notebook' },
  },
  {
    id: 'youth-mural-workshop',
    type: 'event',
    tags: ['events', 'arts'],
    weight: 'medium',
    priority: 82,
    title: 'Youth Mural Workshop Opens Its Doors to New Painters',
    body: 'Teaching artists will demonstrate surface preparation, color mixing, and collaborative sketching in this fictional workshop. No prior painting experience is assumed.',
    meta: { kicker: 'Arts', timestamp: 'Sep. 10, 2026', deck: 'A sample hands-on workshop invites teenagers to help develop a neighborhood mural concept.' },
    datetime: { start: '2026-09-19T10:00:00-05:00', end: '2026-09-19T14:00:00-05:00', cost: 'Example: free' },
    location: { address: 'Example Arts Hall', city: 'Minneapolis' },
    source: { name: 'MN Together design fixture' },
    link: { label: 'View event' },
  },
  {
    id: 'bus-stop-benches',
    type: 'story',
    tags: ['transportation', 'community'],
    weight: 'medium',
    priority: 80,
    title: 'The Long Campaign for Five More Bus-Stop Benches',
    body: 'Residents began documenting how long riders stood at five busy transfer points. Their fictional campaign paired photographs with a simple count of older adults and families waiting at each stop.\n\nThe resulting proposal shows how a small piece of street furniture can become a question of access and dignity.',
    meta: {
      kicker: 'Getting Around',
      byline: 'By Neve Ortiz',
      timestamp: 'Sep. 9, 2026',
      deck: 'Residents made the case for seating with patient observation, public testimony, and a map of the people each stop serves.',
    },
    location: { city: 'Saint Paul' },
    source: { name: 'MN Together design fixture' },
    link: { label: 'Read story' },
  },
  {
    id: 'tenant-letter-clinic',
    type: 'aid',
    tags: ['resources', 'housing'],
    weight: 'medium',
    priority: 78,
    title: 'Tenant Letter Clinic Offers Help Organizing Repair Requests',
    body: 'This fictional clinic helps renters turn notes and photographs into a dated repair request. It is not legal advice or a real service listing.',
    meta: {
      kicker: 'Housing help',
      timestamp: 'Sep. 9, 2026',
      deck: 'A sample drop-in clinic focuses on documenting maintenance problems clearly and keeping copies.',
    },
    datetime: { start: '2026-09-22T17:30:00-05:00', cost: 'Example: free' },
    location: { address: 'Example Community Room', city: 'Minneapolis' },
    status: { state: 'Example listing', verified: 'Not verified — design fixture' },
    source: { name: 'MN Together design fixture' },
    link: { label: 'View details' },
  },
  {
    id: 'garden-harvest-table',
    type: 'event',
    tags: ['events', 'food'],
    weight: 'light',
    priority: 76,
    title: 'Garden Harvest Table and Seed Swap',
    body: 'Neighbors can bring labeled seeds or extra produce to this fictional event listing. The example demonstrates date, location, and cost fields.',
    meta: {
      kicker: 'Saturday',
      timestamp: 'Sep. 8, 2026',
      deck: 'A sample all-ages harvest table pairs a produce exchange with seed-saving demonstrations.',
    },
    datetime: { start: '2026-09-26T09:00:00-05:00', end: '2026-09-26T12:00:00-05:00', cost: 'Example: free' },
    location: { address: 'Example Garden Lot', city: 'Saint Paul' },
    source: { name: 'MN Together design fixture' },
    link: { label: 'View event' },
  },
  {
    id: 'bicycle-repair-hours',
    type: 'business',
    tags: ['resources', 'transportation'],
    weight: 'light',
    priority: 74,
    title: 'Open Bench Hours for Basic Bicycle Repairs',
    body: 'A fictional community repair bench offers stands and common tools for small adjustments. The listing avoids operational contact information because it is example content.',
    meta: { kicker: 'Repair', timestamp: 'Sep. 7, 2026', deck: 'A sample open shop provides tools and guidance for flats, brakes, and fit checks.' },
    location: { address: 'Example Mobility Workshop', city: 'Minneapolis' },
    status: { state: 'Example listing', verified: 'Not verified — design fixture' },
    source: { name: 'MN Together design fixture' },
    link: { label: 'View details' },
  },
  {
    id: 'newcomer-language-tables',
    type: 'event',
    tags: ['events', 'education'],
    weight: 'medium',
    priority: 72,
    title: 'Newcomer Language Tables Begin a Six-Week Session',
    body: 'Volunteer facilitators lead small fictional conversation groups organized around everyday tasks such as transit, school forms, and grocery shopping.',
    meta: {
      kicker: 'Learning',
      timestamp: 'Sep. 6, 2026',
      deck: 'A sample series makes room for English practice through ordinary conversation and shared meals.',
    },
    datetime: { start: '2026-09-24T18:00:00-05:00', recurring: true, cost: 'Example: free' },
    location: { address: 'Example Learning Center', city: 'Saint Paul' },
    source: { name: 'MN Together design fixture' },
    link: { label: 'View event' },
  },
  {
    id: 'pantry-delivery-drivers',
    type: 'need',
    tags: ['resources', 'volunteer', 'food'],
    weight: 'medium',
    priority: 70,
    title: 'Sample Pantry Route Seeks Six Thursday Drivers',
    body: 'This fictional request asks drivers to collect packed grocery boxes and follow a short delivery route. It is included only to test eligibility and schedule details.',
    meta: {
      kicker: 'Volunteer need',
      timestamp: 'Sep. 6, 2026',
      deck: 'A prototype volunteer listing shows commitment, route, and access details without hiding them.',
    },
    datetime: { start: '2026-09-24T15:30:00-05:00', recurring: true },
    location: { city: 'Minneapolis' },
    status: { state: 'Example need', verified: 'Not verified — design fixture' },
    source: { name: 'MN Together design fixture' },
    link: { label: 'View details', deadline: 'Example deadline: Sep. 20' },
    media: true,
  },
  {
    id: 'northside-housing-data',
    type: 'reference',
    tags: ['housing', 'civic'],
    weight: 'medium',
    priority: 68,
    title: 'A Reader’s Guide to Northside Housing Data',
    body: 'This fictional reference explains the difference between asking rent, contracted rent, and total housing cost. It also notes where averages can obscure conditions faced by lower-income households.\n\nThe article demonstrates how context can keep a compact data story from overstating its evidence.',
    meta: {
      kicker: 'Reading the numbers',
      byline: 'By Amina Cole',
      timestamp: 'Sep. 5, 2026',
      deck: 'Three definitions that change what a rent chart appears to say.',
    },
    source: { name: 'MN Together design fixture' },
    link: { label: 'Read guide' },
  },
  {
    id: 'small-business-window',
    type: 'person',
    tags: ['community', 'business'],
    weight: 'light',
    priority: 66,
    title: 'From the Window: A Baker Watches the Block Wake Up',
    body: 'A fictional first-person column follows the two quiet hours before a neighborhood bakery opens. Deliveries, bus riders, and dog walkers make an informal clock.\n\nThe piece exists to test a portrait-led profile within the broader edition.',
    meta: {
      kicker: 'People',
      byline: 'As told to MN Together',
      timestamp: 'Sep. 4, 2026',
      deck: 'An early-morning view of one block, told by the person who turns on its first lights.',
    },
    media: true,
    person: { name: 'Leah M.', role: 'Fictional neighborhood baker' },
    location: { city: 'Minneapolis' },
    source: { name: 'MN Together design fixture' },
    link: { label: 'Read profile' },
  },
  {
    id: 'free-tax-prep-orientation',
    type: 'aid',
    tags: ['resources', 'money'],
    weight: 'medium',
    priority: 64,
    title: 'Free Tax-Preparation Orientation for First-Time Filers',
    body: 'This fictional orientation explains what documents a filer may need and how a sample appointment process works. It does not offer tax advice or represent a live program.',
    meta: { kicker: 'Money', timestamp: 'Sep. 3, 2026', deck: 'A sample orientation helps first-time filers assemble documents before an appointment.' },
    datetime: { start: '2026-10-03T11:00:00-05:00', cost: 'Example: free' },
    location: { address: 'Example Service Center', city: 'Saint Paul' },
    status: { state: 'Example listing', verified: 'Not verified — design fixture' },
    source: { name: 'MN Together design fixture' },
    link: { label: 'View details' },
  },
  {
    id: 'winter-coat-sorting',
    type: 'action',
    tags: ['resources', 'volunteer'],
    weight: 'light',
    priority: 62,
    title: 'Coat-Sorting Shift Needs Careful Labelers',
    body: 'A fictional volunteer shift sorts donated coats by size and condition. The listing is designed to show physical requirements and a defined end time.',
    meta: { kicker: 'Give time', timestamp: 'Sep. 3, 2026', deck: 'A sample two-hour shift prepares winter clothing for distribution.' },
    datetime: { start: '2026-09-27T13:00:00-05:00', end: '2026-09-27T15:00:00-05:00' },
    location: { address: 'Example Donation Hub', city: 'Minneapolis' },
    status: { state: 'Example need', verified: 'Not verified — design fixture' },
    source: { name: 'MN Together design fixture' },
    link: { label: 'View details', deadline: 'Example deadline: Sep. 25' },
  },
  {
    id: 'after-school-tutors',
    type: 'need',
    tags: ['resources', 'volunteer', 'education'],
    weight: 'medium',
    priority: 60,
    title: 'After-School Reading Partners Requested for Tuesdays',
    body: 'This fictional program pairs adult volunteers with elementary readers for a ten-week session. It is included to test recurring schedules and commitment details.',
    meta: {
      kicker: 'Volunteer need',
      timestamp: 'Sep. 2, 2026',
      deck: 'A prototype listing clearly states the weekly commitment for prospective reading partners.',
    },
    datetime: { start: '2026-09-29T15:30:00-05:00', recurring: true },
    location: { address: 'Example Elementary School', city: 'Saint Paul' },
    status: { state: 'Example need', verified: 'Not verified — design fixture' },
    source: { name: 'MN Together design fixture' },
    link: { label: 'View details', deadline: 'Example deadline: Sep. 21' },
  },
  {
    id: 'food-shelf-eligibility',
    type: 'reference',
    tags: ['resources', 'food'],
    weight: 'light',
    priority: 58,
    title: 'Before You Go: Understanding Sample Food-Shelf Eligibility Notes',
    body: 'This fictional reference shows how a resource page can spell out residency, identification, household, and visit-frequency details in full sentences.',
    meta: { kicker: 'Know before you go', timestamp: 'Sep. 2, 2026', deck: 'A sample checklist keeps eligibility details visible before a trip.' },
    location: { city: 'Twin Cities' },
    status: { state: 'Example guide', verified: 'Not verified — design fixture' },
    source: { name: 'MN Together design fixture' },
    link: { label: 'Read guide' },
  },
  {
    id: 'community-fridge-stewards',
    type: 'action',
    tags: ['resources', 'volunteer', 'food'],
    weight: 'light',
    priority: 56,
    title: 'Community Fridge Seeks Weekend Cleaning Stewards',
    body: 'A fictional rotation asks volunteers to wipe shelves, record temperatures, and discard unsafe items according to posted guidance.',
    meta: { kicker: 'Give time', timestamp: 'Sep. 1, 2026', deck: 'A sample stewardship role lists tasks plainly and keeps the shift short.' },
    datetime: { start: '2026-09-26T10:00:00-05:00', recurring: true },
    location: { address: 'Example Community Fridge', city: 'Minneapolis' },
    status: { state: 'Example need', verified: 'Not verified — design fixture' },
    source: { name: 'MN Together design fixture' },
    link: { label: 'View details' },
  },
  {
    id: 'renters-record-keeping',
    type: 'reference',
    tags: ['resources', 'housing'],
    weight: 'light',
    priority: 54,
    title: 'A Simple Record-Keeping Checklist for Renters',
    body: 'Keep dated copies of notices, requests, responses, receipts, and photographs together. This fictional reference demonstrates a practical checklist and does not provide legal advice.',
    meta: { kicker: 'Housing help', timestamp: 'Aug. 31, 2026', deck: 'A sample checklist for keeping repair requests and responses in one place.' },
    status: { state: 'Example guide', verified: 'Not verified — design fixture' },
    source: { name: 'MN Together design fixture' },
    link: { label: 'Read guide' },
  },
  {
    id: 'autumn-walk-audit',
    type: 'event',
    tags: ['events', 'transportation'],
    weight: 'light',
    priority: 52,
    title: 'Autumn Walk Audit Maps Difficult Crossings',
    body: 'Participants in this fictional event note signal timing, curb conditions, lighting, and places where a route feels unclear. The sample emphasizes what to bring and how long the walk lasts.',
    meta: { kicker: 'Public realm', timestamp: 'Aug. 30, 2026', deck: 'A sample guided walk records barriers along a neighborhood route.' },
    datetime: { start: '2026-09-20T14:00:00-05:00', end: '2026-09-20T15:30:00-05:00', cost: 'Example: free' },
    location: { address: 'Example Transit Station', city: 'Saint Paul' },
    source: { name: 'MN Together design fixture' },
    link: { label: 'View event' },
  },
];

const LONG_TITLES = {
  'library-night-hours': 'Three Neighborhood Libraries Test Later Weeknight Hours for Students, Shift Workers, Families, and Everyone Who Needs a Quiet Place After Dinner',
  'block-club-tool-library': 'A Block Club’s Volunteer-Run Tool Library Makes Home Repairs, Garden Work, and Hard-Won Practical Knowledge a Shared Affair',
  'tenant-letter-clinic': 'Tenant Letter Clinic Offers Step-by-Step Help Organizing Photographs, Dates, Repair Requests, Landlord Responses, and Copies for Personal Records',
  'food-shelf-eligibility': 'Before You Go: Understanding Residency, Identification, Household, Visit-Frequency, and Pickup Notes in a Sample Food-Shelf Listing',
};

export function getFixture(name = 'standard') {
  return POSTS.map((post) => {
    const copy = { ...post, meta: { ...post.meta } };
    if (name === 'long' && LONG_TITLES[post.id]) copy.title = LONG_TITLES[post.id];
    if (name === 'no-images') delete copy.media;
    return copy;
  });
}

export const isResource = (post) => post.type === 'aid' || post.type === 'reference';
export const kickerOf = (post) => post.meta.kicker ?? post.tags[0] ?? post.type;

export function eventDate(value) {
  if (!value) return null;
  const date = new Date(value);
  if (Number.isNaN(date.valueOf())) return null;
  const f = (o) => new Intl.DateTimeFormat('en-US', { timeZone: 'America/Chicago', ...o }).format(date);
  return {
    month: f({ month: 'short' }),
    day: f({ day: 'numeric' }),
    detail: f({ month: 'short', day: 'numeric', weekday: 'short', hour: 'numeric', minute: '2-digit' }),
  };
}

export function factsOf(post) {
  const detail = eventDate(post.datetime?.start)?.detail;
  return [detail, post.location?.city, post.datetime?.cost, post.status?.state].filter(Boolean).join(' · ');
}

export function itemLabel(post) {
  const start = post.type === 'event' && post.datetime?.start ? new Date(post.datetime.start) : null;
  if (start && !Number.isNaN(start.valueOf())) {
    return new Intl.DateTimeFormat('en-US', { timeZone: 'America/Chicago', weekday: 'short', month: 'short', day: 'numeric' }).format(start);
  }
  return post.meta.kicker ?? post.type;
}

/* --------------------- Height estimator (measure.ts parity) --------------------- */
let mCtx = null;
const mCache = new Map();
const clamp = (min, v, max) => Math.min(max, Math.max(min, v));
const DISPLAY = '"Fabric Serif"';
const SANS = '"Fabric Sans"';
const PANEL_PADDING = 18;
const GAP = 38;
const STACK_GAP = 27;
const PHOTO_LOSS = 300;
const CAPTION = 'A placeholder for a photograph. Prism sample';

function lineCount(text, font, width, letterSpacing = 0, upper = false, firstWidth = width) {
  if (!text) return 0;
  const key = `${font}|${letterSpacing}|${upper}|${Math.round(width)}|${Math.round(firstWidth)}|${text}`;
  if (mCache.has(key)) return mCache.get(key);
  mCtx ??= document.createElement('canvas').getContext('2d');
  if (!mCtx) return 1;
  mCtx.font = font;
  if ('letterSpacing' in mCtx) mCtx.letterSpacing = `${letterSpacing}px`;
  const words = (upper ? text.toUpperCase() : text).split(/\s+/).filter(Boolean);
  let lines = 1;
  let line = '';
  for (const word of words) {
    const next = line ? `${line} ${word}` : word;
    if (line && mCtx.measureText(next).width > (lines === 1 ? firstWidth : width)) {
      lines += 1;
      line = word;
    } else {
      line = next;
    }
  }
  mCache.set(key, lines);
  return lines;
}

function titleSize(role, pageWidth) {
  const cqi = pageWidth / 100;
  const narrow = pageWidth < 700;
  switch (role) {
    case 'lead': return narrow ? 28 : clamp(32, 2.9 * cqi, 38);
    case 'supporting': return narrow ? 24 : clamp(24, 2 * cqi, 26);
    case 'brief': return clamp(21, 1.7 * cqi, 22);
    case 'neighborhood':
    case 'equal': return clamp(24, 2.15 * cqi, 28);
    case 'ledger': return 21;
    case 'spine': return narrow ? 28 : clamp(32, 3 * cqi, 40);
    case 'second': return narrow ? 22 : 24;
    case 'item': return 16;
  }
}

export function photoHeight(width) {
  return Math.round((width * 2) / 3 + 10 + lineCount(CAPTION, `400 13px ${SANS}`, width) * 13 * 1.4);
}

export function estimateStory(post, role, width, pageWidth) {
  if (role === 'item') {
    return Math.round(lineCount(`${itemLabel(post)}: ${post.title}`, `500 16px ${SANS}`, width) * 16 * 1.4 + 25);
  }
  const panel = isResource(post) && (role === 'neighborhood' || role === 'ledger' || role === 'equal');
  const hasPhoto = post.media != null && ['lead', 'supporting', 'neighborhood', 'equal'].includes(role);
  const compact = role === 'brief' || role === 'ledger';
  const inner = panel ? width - 2 * PANEL_PADDING : width;
  let h = panel ? 2 * PANEL_PADDING : 0;
  if (hasPhoto) h += (inner * 2) / 3 + 10 + lineCount(CAPTION, `400 13px ${SANS}`, inner) * 13 * 1.4 + 16;
  const isEvent = post.type === 'event' && post.datetime?.start != null;
  h += 13 * 1.4 + 10;
  const size = titleSize(role, pageWidth);
  h += lineCount(post.title, `700 ${size}px ${DISPLAY}`, inner, -0.01 * size, false, isEvent ? inner - 70 : inner) * size * 1.18 + (role === 'lead' ? 12 : 10);
  if (post.meta.deck) {
    const deckSize = role === 'lead' || role === 'spine' ? 17 : compact ? 15 : 16;
    h += lineCount(post.meta.deck, `400 ${deckSize}px ${SANS}`, inner) * deckSize * 1.4;
  }
  if (role === 'lead') {
    const first = post.body.split(/\n\n+/)[0];
    h += 16 + lineCount(first, `400 16px ${SANS}`, inner) * 16 * 1.5;
  }
  const facts = factsOf(post);
  if (facts) h += 10 + lineCount(facts, `600 13px ${SANS}`, inner, 0.78, true) * 13 * 1.4;
  if (compact) h += 32;
  return Math.round(h);
}

/* --------------------- All 7 Layout Engines (engine.ts parity) --------------------- */
const breakpointOf = (w) => (w >= 1000 ? 'wide' : w >= 700 ? 'mid' : 'narrow');
const stackH = (hs) => hs.reduce((a, b) => a + b, 0) + Math.max(0, hs.length - 1) * STACK_GAP;
const cut = (items, sizes) => {
  let start = 0;
  return sizes.map((len) => items.slice(start, (start += len)));
};

function editorialOrder(posts) {
  return posts.map((post, index) => ({ post, index }))
    .sort((a, b) => b.post.priority - a.post.priority || a.index - b.index)
    .map(({ post }) => post);
}

function splitColumns(heights, cols) {
  const n = heights.length;
  if (!n) return { sizes: [], empty: 0 };
  const k = Math.min(cols, n);
  const run = (i, j) => stackH(heights.slice(i, j));
  const best = Array.from({ length: k + 1 }, () => new Array(n + 1).fill(Infinity));
  const from = Array.from({ length: k + 1 }, () => new Array(n + 1).fill(0));
  best[0][0] = 0;
  for (let c = 1; c <= k; c++) {
    for (let j = c; j <= n; j++) {
      for (let i = c - 1; i < j; i++) {
        const v = Math.max(best[c - 1][i], run(i, j));
        if (v < best[c][j]) { best[c][j] = v; from[c][j] = i; }
      }
    }
  }
  const sizes = [];
  for (let c = k, j = n; c > 0; c--) {
    const i = from[c][j];
    sizes.unshift(j - i);
    j = i;
  }
  let start = 0;
  const hs = sizes.map((len) => { const h = run(start, start + len); start += len; return h; });
  const tallest = Math.max(...hs);
  return { sizes, empty: hs.reduce((sum, h) => sum + tallest - h, 0) + (cols - k) * tallest };
}

function fitLead(queue, cell, o) {
  if (!queue.length) return null;
  const bp = breakpointOf(o.pageWidth);
  const W = o.pageWidth;
  const lead = queue.splice(0, 1);
  let supportCount = Math.min(2, queue.length);
  let briefCount = Math.min(3, Math.max(0, queue.length - supportCount));
  if (bp === 'wide' && queue.length > 2) {
    const leadW = (W - 2 * GAP) / 2;
    const stackW = (W - 2 * GAP) / 4;
    const leadH = o.heightOf(lead[0], 'lead', leadW);
    let best = Infinity;
    for (let sc = 2; sc <= Math.min(3, queue.length); sc++) {
      const supportH = stackH(queue.slice(0, sc).map((p) => o.heightOf(p, 'supporting', stackW)));
      for (let k = Math.min(2, queue.length - sc); k <= Math.min(6, queue.length - sc); k++) {
        const briefsH = stackH(queue.slice(sc, sc + k).map((p) => o.heightOf(p, 'brief', stackW)));
        const tallest = Math.max(leadH, supportH, briefsH);
        const empty = tallest * 3 - leadH - supportH - briefsH;
        if (empty < best) { best = empty; supportCount = sc; briefCount = k; }
      }
    }
  }
  const supporting = queue.splice(0, supportCount);
  const briefs = queue.splice(0, briefCount);
  return {
    kind: 'lead',
    label: 'The week in Minnesota',
    lead: lead.map((p) => cell(p, 'lead')),
    supporting: supporting.map((p) => cell(p, 'supporting')),
    briefs: briefs.map((p) => cell(p, 'brief')),
  };
}

function packRows(queue, maxRows, cols, role, width, o) {
  const rows = [];
  const skipped = new Map();
  while (queue.length && rows.length < maxRows) {
    const cands = queue.slice(0, cols + o.lookahead);
    const h = cands.map((p) => o.heightOf(p, role, width));
    const canStack = cands.map((p) => p.media == null && cols > 1);
    const forced = cands.map((p, i) => i === 0 || (skipped.get(p.id) ?? 0) >= 2);
    const used = new Array(cands.length).fill(false);
    let best = null;
    const columns = [];
    const score = () => {
      if (forced.some((f, i) => f && !used[i])) return;
      const heights = columns.map((c) => stackH(c.map((i) => h[i])));
      const tallest = Math.max(...heights);
      const empty = heights.reduce((sum, x) => sum + (tallest - x), 0) + (cols - columns.length) * tallest;
      const chosen = columns.flat().sort((a, b) => a - b);
      const moved = chosen.reduce((sum, idx, j) => sum + (idx - j), 0);
      const stacks = columns.filter((c) => c.length > 1).length;
      const types = columns.map((c) => cands[c[0]].type);
      const repeats = types.length - new Set(types).size;
      const cost = empty + o.orderCost * moved + 12 * stacks + 20 * repeats;
      if (!best || cost < best.cost) best = { cost, columns: columns.map((c) => [...c]) };
    };
    const place = (minFirst) => {
      if (columns.length === cols) return score();
      if (columns.length > 0 && used.every((u, i) => u || i >= cands.length)) score();
      for (let i = minFirst; i < cands.length; i++) {
        if (used[i]) continue;
        used[i] = true;
        columns.push([i]);
        place(i + 1);
        if (canStack[i]) {
          for (let k = i + 1; k < cands.length; k++) {
            if (used[k] || !canStack[k]) continue;
            used[k] = true;
            columns[columns.length - 1] = [i, k];
            place(i + 1);
            used[k] = false;
          }
        }
        columns.pop();
        used[i] = false;
      }
    };
    place(0);
    const pick = best?.columns ?? [[0]];
    const chosen = new Set(pick.flat());
    const last = Math.max(...chosen);
    cands.forEach((p, i) => {
      if (!chosen.has(i) && i < last) skipped.set(p.id, (skipped.get(p.id) ?? 0) + 1);
    });
    rows.push(pick.map((c) => c.map((i) => cands[i])));
    const ids = new Set([...chosen].map((i) => cands[i].id));
    for (let i = queue.length - 1; i >= 0; i--) if (ids.has(queue[i].id)) queue.splice(i, 1);
  }
  return rows;
}

const HELP_TYPES = new Set(['aid', 'need', 'action', 'business']);
const TOPICS = [
  { slug: 'community', label: 'Community', sublabel: 'People and projects around the Twin Cities' },
  { slug: 'housing', label: 'Housing', sublabel: 'Repairs, rent, and records' },
  { slug: 'food', label: 'Food', sublabel: 'Meals, pantries, and harvests' },
  { slug: 'events', label: 'Events', sublabel: 'Coming up this week' },
  { slug: 'transportation', label: 'Getting around', sublabel: 'Benches, bikes, and crossings' },
];

function geometryOf(W) {
  const bp = breakpointOf(W);
  if (bp === 'wide') {
    return { bp, spine: ((W - 2 * GAP) * 555) / 1269, featurePhoto: ((W - GAP) * 753) / 1308, side: ((W - 2 * GAP) * 357) / 1269, listBelow: false };
  }
  const half = bp === 'mid' ? (W - GAP) / 2 : W;
  return { bp, spine: half, featurePhoto: half, side: half, listBelow: true };
}

function pickList(lights, target, width, max, o) {
  if (target <= 0) return [];
  let best = 0, bestCost = target, h = 0;
  for (let k = 1; k <= Math.min(max, lights.length); k++) {
    h += o.heightOf(lights[k - 1], 'item', width);
    const cost = h <= target ? target - h : 2 * (h - target);
    if (cost < bestCost) { bestCost = cost; best = k; }
  }
  return lights.splice(0, best);
}

function buildRows(posts, cell, g, o, featureFirst) {
  const anchors = posts.filter((p) => p.weight !== 'light' || p.media != null);
  const lights = posts.filter((p) => !anchors.includes(p));
  if (!anchors.length && lights.length) anchors.push(lights.shift());
  const rows = [];
  const rowsLeft = () => anchors.filter((p) => p.media).length + Math.ceil(anchors.filter((p) => !p.media).length / 2);
  while (anchors.length) {
    const share = Math.max(1, Math.ceil(lights.length / Math.max(1, rowsLeft())));
    const a = anchors.shift();
    const spineH = o.heightOf(a, 'spine', g.spine);
    if (a.media && featureFirst && rows.length === 0) {
      const room = g.listBelow ? 0 : o.photoHeightOf(g.featurePhoto) - spineH - 24;
      rows.push({ kind: 'row', template: 'feature', anchor: cell(a, 'spine'), second: null, list: pickList(lights, room, g.spine, Math.min(2, share), o).map((p) => cell(p, 'item')) });
      continue;
    }
    let second = null, middleH = 0;
    if (a.media) {
      middleH = o.photoHeightOf(g.side);
    } else {
      const next = anchors.findIndex((p) => p.media == null);
      if (next >= 0) second = anchors.splice(next, 1)[0];
      else if (lights.length > 1) second = lights.shift();
      middleH = second ? o.heightOf(second, 'second', g.side) : 0;
    }
    const target = g.listBelow ? 210 : Math.max(spineH, middleH);
    const list = pickList(lights, target, g.side, Math.min(4, share + (rowsLeft() === 0 ? lights.length : 0)), o);
    const template = a.media && !list.length && a.weight !== 'light' ? 'feature' : 'split';
    rows.push({ kind: 'row', template, anchor: cell(a, 'spine'), second: second ? cell(second, 'second') : null, list: list.map((p) => cell(p, 'item')) });
  }
  return { rows, leftover: lights };
}

function makePackage(posts, label, sublabel, isTinted, cell, g, o) {
  const { rows, leftover } = buildRows(posts, cell, g, o, false);
  const cols = g.bp === 'wide' ? 3 : g.bp === 'mid' ? 2 : 1;
  const width = (o.pageWidth - (cols - 1) * GAP) / cols;
  const { sizes } = splitColumns(leftover.map((p) => o.heightOf(p, 'item', width)), cols);
  return { kind: 'package', label, sublabel, isTinted, rows, tail: cut(leftover, sizes).map((c) => c.map((p) => cell(p, 'item'))) };
}

export function layoutEdition(posts, engine = 'study', pageWidth = 1200) {
  const ordered = editorialOrder(posts);
  const rank = new Map(ordered.map((p, i) => [p.id, i]));
  const cell = (post, role) => ({ id: post.id, role, hasImage: post.media != null, rank: rank.get(post.id) });
  const o = {
    pageWidth,
    orderCost: 40,
    lookahead: 3,
    photoHeightOf: photoHeight,
    heightOf: (post, role, width) => estimateStory(post, role, width, pageWidth),
  };

  if (engine === 'equal') {
    const bands = [];
    for (let i = 0; i < ordered.length; i += 3) bands.push({ kind: 'equal', cells: ordered.slice(i, i + 3).map((p) => cell(p, 'equal')) });
    return bands;
  }
  if (engine === 'study') {
    const bands = [];
    const lead = ordered.slice(0, 6);
    if (lead.length) bands.push({ kind: 'lead', label: 'The week in Minnesota', lead: lead.slice(0, 1).map((p) => cell(p, 'lead')), supporting: lead.slice(1, 3).map((p) => cell(p, 'supporting')), briefs: lead.slice(3).map((p) => cell(p, 'brief')) });
    const around = ordered.slice(6, 15);
    if (around.length) {
      const rows = Array.from({ length: Math.ceil(around.length / 3) }, (_, r) => around.slice(r * 3, r * 3 + 3).map((p) => cell(p, 'neighborhood')));
      bands.push({ kind: 'trios', label: 'Around the neighborhood', rows });
    }
    const ledger = ordered.slice(15);
    if (ledger.length) bands.push({ kind: 'ledger', label: 'Help & ways to take part', cells: ledger.map((p) => cell(p, 'ledger')) });
    return bands;
  }
  if (engine === 'spine' || engine === 'packages' || engine === 'front') {
    const g = geometryOf(o.pageWidth);
    const help = ordered.filter((p) => HELP_TYPES.has(p.type));
    const main = ordered.filter((p) => !HELP_TYPES.has(p.type));
    const bands = [];
    if (engine === 'packages') {
      const top = main.shift();
      if (top) bands.push(...buildRows([top], cell, g, o, true).rows);
      const known = new Set(TOPICS.map((t) => t.slug));
      const topicOf = (p, skip) => p.tags.find((t) => known.has(t) && t !== skip) ?? 'community';
      const groups = new Map();
      for (const p of main) groups.set(topicOf(p), [...(groups.get(topicOf(p)) ?? []), p]);
      for (const [slug, groupPosts] of [...groups]) {
        if (groupPosts.length > 1 || groups.size === 1) continue;
        groups.delete(slug);
        const home = topicOf(groupPosts[0], slug);
        const target = groups.has(home) ? home : 'community';
        groups.set(target, [...(groups.get(target) ?? []), ...groupPosts]);
      }
      const byRank = [...groups].sort((a, b) => ordered.indexOf(a[1][0]) - ordered.indexOf(b[1][0]));
      for (const [slug, groupPosts] of byRank) {
        groupPosts.sort((a, b) => ordered.indexOf(a) - ordered.indexOf(b));
        const topic = TOPICS.find((t) => t.slug === slug);
        bands.push(makePackage(groupPosts, topic.label, topic.sublabel, false, cell, g, o));
      }
    } else {
      const queue = [...main];
      if (engine === 'front') {
        const lead = fitLead(queue, cell, o);
        if (lead) bands.push(lead);
      }
      const { rows, leftover } = buildRows(queue, cell, g, o, engine === 'spine');
      bands.push(...rows);
      if (leftover.length) bands.push(makePackage(leftover, 'Also this week', 'Short notes from around the Twin Cities', false, cell, g, o));
    }
    if (help.length) bands.push(makePackage(help, 'Help & ways to take part', 'Clinics, shifts, and sign-ups', true, cell, g, o));
    return bands;
  }

  // balanced | columns
  const bp = breakpointOf(o.pageWidth);
  const W = o.pageWidth;
  const bands = [];
  const queue = [...ordered];
  const lead = fitLead(queue, cell, o);
  if (lead) bands.push(lead);
  const aroundCols = bp === 'wide' ? 3 : bp === 'mid' ? 2 : 1;
  const ledgerCols = bp === 'narrow' ? 1 : 2;
  const colW = (cols) => (W - (cols - 1) * GAP) / cols;
  if (engine === 'balanced') {
    const aroundRows = bp === 'wide' ? 3 : bp === 'mid' ? 4 : 9;
    const around = packRows(queue, aroundRows, aroundCols, 'neighborhood', colW(aroundCols), o);
    if (around.length) bands.push({ kind: 'rows', label: 'Around the neighborhood', variant: 'around', cols: aroundCols, rows: around.map((r) => r.map((s) => s.map((p) => cell(p, 'neighborhood')))) });
    const ledger = packRows(queue, Infinity, ledgerCols, 'ledger', colW(ledgerCols), o);
    if (ledger.length) bands.push({ kind: 'rows', label: 'Help & ways to take part', variant: 'ledger', cols: ledgerCols, rows: ledger.map((r) => r.map((s) => s.map((p) => cell(p, 'ledger')))) });
  } else {
    const aroundH = queue.map((p) => o.heightOf(p, 'neighborhood', colW(aroundCols)));
    const ledgerH = queue.map((p) => o.heightOf(p, 'ledger', colW(ledgerCols)));
    let take = Math.min(9, queue.length), best = Infinity;
    for (let m = Math.min(7, queue.length); m <= Math.min(12, queue.length); m++) {
      const lostPhotos = queue.slice(m).filter((p) => p.media != null).length;
      const empty = splitColumns(aroundH.slice(0, m), aroundCols).empty + splitColumns(ledgerH.slice(m), ledgerCols).empty + PHOTO_LOSS * lostPhotos;
      if (empty < best - 1 || (Math.abs(empty - best) <= 1 && Math.abs(m - 9) < Math.abs(take - 9))) {
        best = Math.min(best, empty);
        take = m;
      }
    }
    const around = queue.splice(0, take);
    const aroundSplit = splitColumns(aroundH.slice(0, take), aroundCols).sizes;
    if (around.length) bands.push({ kind: 'columns', label: 'Around the neighborhood', variant: 'around', columns: cut(around, aroundSplit).map((c) => c.map((p) => cell(p, 'neighborhood'))) });
    const ledger = queue.splice(0);
    const ledgerSplit = splitColumns(ledgerH.slice(take), ledgerCols).sizes;
    if (ledger.length) bands.push({ kind: 'columns', label: 'Help & ways to take part', variant: 'ledger', columns: cut(ledger, ledgerSplit).map((c) => c.map((p) => cell(p, 'ledger'))) });
  }
  return bands;
}
