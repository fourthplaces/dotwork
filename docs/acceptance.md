# Acceptance criteria

What Dotwork must do, written as behaviour that can be checked. It says nothing about how the
code is arranged, so it stays true if the architecture changes: a rewrite is done when every line
here still holds.

Each line ends with how it is checked today:

- **T** an automated test (`pnpm test`)
- **E** the end-to-end run in a real browser (`pnpm e2e path/to/export.pdf`)
- **H** by hand only. Nothing automatic would catch it breaking.

When behaviour is added or changed, this file changes in the same commit.

## 1. Documents and folders

1.1 The Studio's sidebar is headed "Documents" and lists pages that belong to no folder, then the folders. **H**
1.2 Clicking "Documents" shows the root: the top-level folders and the pages outside any folder. The Studio opens there. **H**
1.3 The "more" button beside "Documents" offers New page and New folder. **H**
1.4 A page can exist outside any folder. **T**
1.5 A folder can hold folders, one level deep. A folder that holds folders cannot be put inside another. **T**
1.6 Clicking a folder opens it in the sidebar: the folders inside it and its pages are listed under it; other folders close. **H**
1.7 Hovering a folder shows a "more" button and an eye. The menu has New folder inside (top-level only), New page, Rename, Delete. Right-click opens the same menu. **H**
1.8 Renaming a folder or page happens in place. **H**
1.9 Deleting a folder asks first, says how many pages go with it, and removes them. **H**
1.10 A page can be dragged by its cell, or by its row in the sidebar (at the root, or under its open folder). Dropped on a page it takes that place; on a folder it moves there; on "Documents" it leaves its folder for the root. Its menu can also move it out. **H**
1.11 A folder's eye hides or shows it. Showing asks first. **H**
1.12 Deleting a page asks first. **H**
1.13 The same sidebar is on every Studio screen. While a page is open, its folder is open in the sidebar and the page is marked there; another page, a folder or Documents can be opened from it, and what was being typed is saved first. **H**

## 2. Importing from the tablet

2.1 A PDF dropped on an open folder becomes pages: one per PDF page, as drafts, in order. **E**
2.2 Progress shows in the sidebar while it is read, and goes away a few seconds after it finishes. **E**
2.3 Blank PDF pages are skipped. **T**
2.4 The first line of a page is its title. Broken ligatures in titles ("Su ering") are mended. **T**
2.5 Dropping the same PDF again does not duplicate pages already in that folder (matched by title). **T**
2.6 Each sketch on a PDF page is cut out, kept with the page at the line it was drawn under, and traced into a particle picture. **T**
2.7 A PDF dropped while Documents is open becomes pages at the root, outside any folder. **H**

## 3. The writer

3.1 The page's text is edited in place, one paragraph per reading line, under a title. **E**
3.2 Typing is saved by itself within about a second, and when the cursor leaves the text. **E**
3.3 Sketches appear between the lines where they were drawn, not gathered at the top. **E**
3.4 Lines added above a sketch do not change which words it sits among. **H**
3.5 A sketch can be dragged to another line; that is where its picture then appears in the Reader. **H**
3.6 Selecting a sketch or picture and pressing delete takes it off the page. History can bring it back. **T**
3.7 Going from page to page does not blank the screen. **H**
3.8 A line keeps its picture cue when the text around it changes. **T**

## 4. Links and the rabbit

4.1 Highlighting words shows a small bar over them with a link button and an ask-the-companion button. **H**
4.2 The link button opens a chooser: the library, a collection, a page, or a typed web address. **H**
4.3 Linked words show underlined in the writer, with no marks around them. **H**
4.4 With the cursor in a link, the bar offers to remove it. **H**
4.5 On an empty line, a plus appears in the margin; its menu offers a rabbit, which leads to the chosen place and sits on that line. A page has at most one: a new one takes the old one's place. **E**
4.6 In the writer the rabbit shows as the rabbit, with where it leads beside it. **H**
4.7 In the Reader the rabbit appears under the page's last line and leads there. A collection opens where the reader left it, or at its first page. **E**
4.8 In the Reader linked words are underlined and lead to their place; web addresses open in a new tab. **H**
4.9 Links and rabbits are kept in the text as `[words](where)` and `[rabbit](where)`. **T**

## 5. Pictures and the preview

5.1 Under the text is a preview: the particle picture as the Reader draws it at the cursor's line. **H**
5.2 The preview can be stepped line by line, played through, and folded away; folding is remembered. **H**
5.3 With a recording, the audio bar's play drives the preview, which reads along. **E**
5.4 The line shown over the picture has a dark glow, so it reads over bright particles. The Reader's text has the same. **H**
5.5 Clicking a sketch in the writer shows its picture in the preview. **H**

## 6. The companion

6.1 One chat beside the text, on by default. Conversations are kept (see M.16). **H**
6.1a While the companion is working, its waiting line moves: five small particles in the picture's colours circle and breathe beside the word, and light passes through the word. With reduced motion asked for, it is still. **H**
6.2 It knows the page's lines, the highlighted words and the line they are on. **H** (checked against a stand-in AI, not automatically)
6.3 It can search the web and lists its sources. **H**
6.4 It follows the author's standing instructions from Settings. **H**
6.5 It can change a picture's settings: each layer's motion, colour, size, brightness, density; the picture's scale, mist and line. **H**
6.6 It can erase parts of a sketch (labels, stray marks), and put them back. **T**
6.7 It can draw layers of its own from shapes, and spell a word or short phrase in particles. **H**
6.8 It can make a new picture at a line where there is no sketch; the picture appears as a marker in the text. **H**
6.9 It is shown a still of each picture before answering and after each change it makes. **H**
6.10 With no key set, the chat says no AI is connected. **T**

## 7. Recordings

7.1 A bar under the preview is always there, with play at its left. With no recording, play reads the page through at a calm pace. **E**
7.2 The preview has no play button of its own. **E**
7.3 The record button asks for the microphone, counts in from three, records with a live wave and the time, and can be stopped. **H** (checked with a stand-in microphone)
7.4 After stopping, the take can be listened to, then kept or recorded again. Nothing is saved until it is kept. **H**
7.5 The upload button attaches an audio file. So does dropping one on the bar, the editor, or a page's cell. **E**
7.6 If the browser will not allow the microphone, the bar says so and points to uploading. **H**
7.7 A kept or uploaded recording replaces the draft's; the earlier one stays in history. **T**
7.8 The bar shows a recording's wave and time, plays it, and can remove it (asking first). Removing changes the draft only. **T E**
7.9 With a speech service connected, a recording's words are timed against the page's text, and the bar says so while it happens. **T**
7.10 Timings are kept per line and per word. If the words change afterwards they are set aside; publishing times them afresh. **T**
7.11 With no speech service, or if timing fails, the page still plays, with lines spread across the recording by length. **E**

## 8. History

8.1 Every change to a page's text, recording or pictures adds a point to its history. Nothing is ever removed from it. **T**
8.2 The history bar scrubs through those points; the page shows as it was. **H**
8.3 Typing while scrubbed back makes that version the present one, as a new point. **T**
8.4 Going back changes the draft, never what readers see. **T**
8.5 A picture taken off the page comes back when going back to a point that had it. **T**

## 9. Publishing

9.1 A page has a draft and at most one published version. Editing changes only the draft. **T E**
9.2 The button reads: "Publish" greyed (no recording), "Publish" (ready), "Published" (live, unchanged), "Publish changes" (live, edited since). **E**
9.10 Straight after publishing, the button reads "Published", including for a page whose recording has been timed. Saving the same words again adds no point to history. **T**
9.3 A page cannot be published without a recording. The three starter pages, live without one, may be published again without one. **T**
9.4 Readers see a page only when it is published and its folder and that folder's parent are shown. **T**
9.5 "Discard changes" puts the draft back to the published version; "Unpublish" takes the page out of the Reader and keeps the draft. Both ask first. **T**
9.6 Every published point is marked on the history bar; the one readers see is marked differently. **E**
9.7 A published page with edits waiting says so on its cell in the Library. **H**
9.8 What is published is the text, the recording and each picture whole (where it sits, how it looks and moves) together. **T**
9.9 Changing where a rabbit leads, or any link, reaches readers only when the page is published again. **E**

## 10. The Reader

10.1 The first published page in Documents is what every visitor sees first. **T**
10.2 Black background, white serif text on the left, the particle picture on the right; on a phone held upright, picture above and text below. **H**
10.3 Play starts the recording; lines follow it and words light as they are spoken. When the recording has been timed, each line and word lands on the voice. Without a recording the page keeps a calm reading pace. **E** (timed playback: **H**)
10.4 Paused, the reader scrolls by hand and the picture follows the line reached. **H**
10.5 A page's sketches appear as particle pictures at the lines where they were drawn. **H**
10.6 The library lists collections, then a collection's chapters and pages. **H**
10.7 Every page has an address (`#/collection/page`); reloading stays put and a link to it opens it. **H**
10.8 Arrow keys step lines and pages without skipping. **H**
10.9 A visitor can read the library and nothing else: no drafts, no edits. **T E**

## 11. Signing in and hosting

11.1 With a password set, the Studio shows nothing until the author signs in. Sign-in lasts 30 days. **E**
11.2 Five wrong passwords in a minute and sign-in is refused until the minute passes. **H**
11.3 Changing the password signs every browser out. **T**
11.4 On a public server the app refuses to start without a password. **H**
11.5 One server hands out the Reader at `/`, the Studio at `/studio/` and the API. **E**
11.6 With no password set (the author's own machine) the Studio is open. **T**

## 11a. Markers and how pictures are kept

The design is in [particles.md](particles.md). These lines are added as its steps are built.

M.1 Every particle picture is an animation the page's text refers to by a mark: round the words it is on, `[words](~id)`, or as a line of its own, `[picture](~id)`. Where it sits is nowhere else. **T**
M.2 What a layer is made of (its points) is stored once and never changed; a picture's description only names it. Asking for a picture gives the points back in place. **T**
M.3 A sketch is kept as a source of its marker, with where it came from and whether it was traced. **T**
M.4 How a layer moves is a set of named amounts that combine (drift, shimmer, turn, rise, breathe, swirl, scatter, fall, drawn), not one name. **H**
M.5 Data from earlier forms is carried over by the database's own numbered changes, each whole or not at all: pictures, sketches, conversations and history, with nothing lost. A published page does not read as changed afterwards. **T**
M.6 A change to the tables happens whole or not at all. **H**
M.7 Highlighting words in the writer offers Particles beside Link. Choosing it puts a marker on those words, shown as a thin underline in spectrum colours, and turns the companion to it. **E**
M.8 A mark is part of the text, so it stays on its words through any edit, and is still on them after a reload. **E**
M.9 A marker on words has nothing drawn until the companion draws it; until then it shows nothing in the Reader and the picture before it stays on. **T**
M.10 Asked about an open marker, the companion draws into that marker rather than making a new picture. **H**
M.11 Words carry one animation at a time: marking words that already carry one replaces it on those words. A link on the same words stays. **T**
M.12 An animation the text no longer refers to is off the page but kept: typing its mark back, or going back in history, returns it as it was. **T**
M.13 Marking never changes the words as they are read, so a recording's timings stay good when marks, pictures' lines or the rabbit's line are added, moved or removed. **T**
M.14 Highlighting marked words offers Remove particles. **H**
M.15 Clicking marked words opens that marker: it is lit in the text, the preview shows its picture, and the companion turns to its conversation, with its words at the top and a way back to the page's. **H**
M.16 Conversations with the companion are kept: one for each page and one for each marker. Each is there again after a reload. **T**
M.17 In a marker's conversation the companion is given what was said before in that conversation and not the page's, can change only that marker's picture, and cannot make another. **T**
M.18 A message the AI did not answer (no AI connected, or it failed) is not kept. **T**
M.19 An image dropped into the text, or chosen from the plus on an empty line, gets a line of its own at that place and is traced into particles straight away. A file that is not an image is refused. **T** (the API) / **H** (dropping)
M.20 Clicking a sketch or picture in the text opens its conversation, as clicking marked words does: its image and where it sits are at the top. **H**
M.21 Images go to the companion through the conversation itself: dropped anywhere on a marker's conversation, pasted, or added with the clip. An image waits in the message box, can be taken off again, and goes with the next message. There is no separate list of a marker's images to manage. **H**
M.22 The companion is shown every image kept with the open marker, and is told which came with the message. **T**
M.23 An attached image is only looked at until the companion is asked to make the picture out of it; then it is traced into layers of its own. **T**
M.23a Told to ignore an image, the companion puts it aside and is not shown it again. **H**
M.24 A conversation shows the images each message was sent with, again after a reload. **T**
M.25 A picture can change over time through steps: at its start, its end, a number of seconds in, or a word; each step moves the values it names smoothly over its seconds. Arriving and leaving are steps: from or to fade, mist, draw, scatter, fall. **T**
M.26 With no steps a picture gathers and fades in, and loosens and fades out, as it always has. Readers who ask for reduced motion get no steps. **T**
M.27 The companion can set each layer's knobs and speed and the picture's steps. What it gives is kept only in forms the engine knows. **T**
M.28 After the companion changes a picture, the Studio plays that picture through on the real engine and sends it labelled frames (arriving, around each step, at rest, leaving); it looks at them before it answers, and may correct its change. The waiting line reads "Watching it move". **T** (the round trip) / **H** (the frames)
M.29 Nothing is kept in the conversation until the companion has answered; its changes to the picture are saved as it makes them. **T**
M.30 Under the answer, a marker's conversation says how its picture moves in plain words: Arrives, Stays, Leaves. **H**
M.31 An animation marked on words arrives as the first word its mark touches is spoken; one with a line of its own arrives as the read line above it begins. **T** (which is on) / **H** (in the Reader)
M.32 Reading by hand (not playing), a line shows the last picture on it. **H**
M.33 When the recording has been timed, a step on a word falls on that word as it is spoken. Without timings it falls at an even reading pace. **T**
M.34 The companion can write a behaviour for a layer: a short piece of shader code that says where each particle is, for movement the knobs cannot describe. It may name knobs of its own, which steps can move over time. **H**
M.35 A written behaviour is looked over before it is kept: it must define the one function, stay under a size, and use no loops without a small fixed bound, nothing but functions, and nothing that reaches outside the layer. One that fails is not kept, the rest of the change still happens, and the companion is told why. **T**
M.36 A written behaviour is compiled on the real engine in the author's browser. If it does not compile, the layer moves by the standard behaviour, and the companion is told what the compiler said so it can put it right. **H**
M.37 In the Reader, a layer whose written behaviour does not compile on that device moves by the standard behaviour; nothing else on the page is affected. **H**
M.38 A written behaviour can follow the voice's loudness, how far the reading is through the picture's words, and the reader's pointer. **H**
M.39 What a picture is doing at a given moment depends only on its scene and that moment: asked again, or after asking about a later moment, the answer is the same, and asking changes nothing. **T**
M.40 A step moves the values it names from wherever they are at that moment, smoothly, and leaves the rest alone; a later step takes over from wherever the earlier one had got to. Steps due at the same moment happen in the order written. **T**
M.41 A layer's own clock runs at its speed, including while its speed is changing. **T**
M.42 A step due after a picture has left does not happen. A leaving step is waited for, whether it says where the particles go or only names layers. **T**
M.43 Nothing jumps: through any steps, sent away at any moment, called back at any moment, no value moves abruptly. Called back before it has gone, a picture carries on from what it was doing, and does not arrive a second time. **T**
M.44 A picture arriving by a step does not pop into view, even when the step starts it from values that do not hide it; and it is not also made to fly in. **T**
M.45 Given anything at all for a scene or a time, the score answers with plain finite numbers and does not fail. **T**
M.46 While a page plays, every picture is at its exact moment on the page's clock: seeking back or forward lands on what the picture was doing then. **T** (the schedule) / **H** (in the Reader)
M.47 Pausing lets the picture carry on by itself from where it was, without starting over. Reading by hand, each picture runs from the moment its line is reached. **H**
M.48 A picture held at one moment (for a frame, or by a scrubber) keeps shimmering: its steps stand still, its layers' movement does not. **H**
M.49 What the companion gives for knobs and steps is kept only in forms the score knows; the rules are in one place and the engine, the server and the Reader all use them. **T**
M.50 A picture that draws itself in grows along itself from where a pen would start, spreading to what touches it, with a soft front; it does not appear in rows from top to bottom. A line the companion drew is drawn along its strokes. **H**
M.51 Particles do not all move as one: gathering, scattering and falling, each goes at its own moment (by its own number and by the patch of the picture it is in) and travels on a curve. **H**
M.52 Highlighting words and asking the companion for particles, without pressing Particles, puts the new animation on those words: they are marked in the text and underlined. It makes a picture on a line of its own only when no words were highlighted or named. **E**-like check by hand with a stand-in AI; **H** with a real one
M.53 The companion is shown the page's text with its marks and told what they mean. **T**
M.54 A page read as tokens: an animation is on every word its mark touches, including a word it only partly covers; one mark split in two by the edge of a link is one animation. **T**
M.55 The engine is given animations by id and told which is on, or where each is on its own clock. It is never given a document, a line or a word. **H** (by reading the code: `packages/particles` imports nothing of pages)
M.56 A backup made before marks were kept in the text is refused with a plain message, and changes nothing. **H**

### The stage (the library; not yet used by the Reader or the Studio)

S.1 There is one population of particles and its size never changes. A scene takes the particles it needs; the rest are the background. **T**
S.2 The particles nearest each place are the ones that go to it. **T**
S.3 The stage always goes from where it is: sent anywhere at any moment, including before the last change has finished, every particle carries on from exactly where it is, and its colour from what it is. **T**
S.4 An arrangement shown again leaves its particles exactly as they are. **T**
S.5 A frame that asks for more particles than there are is thinned, every layer alike. **T**
S.6 Sent to no scene, every particle goes back to its own place in the background and looks as it did. **T**
S.7 A scene has one or more frames; a step can change frame at a time, on a word, or as the scene leaves; a scene written without frames is one frame. **T**
S.8 Particles do not travel all at once or in straight lines: each has its own moment, neighbours go nearly together, and each swings a little off the line. **H**
S.9 The stage is given scenes by id and told which to show. It imports nothing that knows of pages, text or the Studio. **H**
S.10 The playground shows the stage by itself: scenes written by hand, going between them, and jumping about faster than the particles arrive. **H**

## 12. Backup

12.1 Settings can download everything as one zip: pages, folders, pictures, history, settings, recordings, sketches. **T**
12.2 Restoring a backup replaces everything in that Studio with it, after a confirmation. **T**
12.3 A damaged or incomplete backup changes nothing. **T**
12.4 A backup made by an earlier form of the Studio (before 2026-11-19, evening) is refused with a plain message, and changes nothing. **H**

## 13. The kit

13.1 Every control, row, card, menu, dialog, strip and conversation part in the Studio comes from the kit. **H**
13.2 All of them can be seen on one page at `#/kit`, each in every state it can be in. **H**
13.4 Colours, type sizes, the control height and corners are each set once. **H**
13.3 A thing that appears on more than one screen (the sidebar, a row in it, a dialog) is one part, not a copy per screen. **H**

## Not yet true (planned)

- Posting to Instagram: one-line posts, reels, swiped posts.
- Nudging a line's start by hand when the timing is off.
- Re-recording from a chosen line, not the whole page.
- Mixing pages and folders in one order in the sidebar.
- Deep research in the background (rootsignal).
- Recordings and sketches locked to signed-in authors until published.
- Storage in S3 or R2; automatic backups.
