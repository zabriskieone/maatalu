// What's new in each version: shown once after an update, and any time from Settings → About.
// Pictures live in public/whatsnew/. The same words go into docs/release-notes/<version>.md for GitHub.

export interface Highlight {
  title: string;
  text: string;
  image?: string;
  /** Where "Show me" goes: a screen, or settings:<section>. */
  open?: string;
}
export interface Release { version: string; month: string; title: string; highlights: Highlight[]; fixes?: string[] }

export const RELEASES: Release[] = [
  {
    version: "0.3.6", month: "December 2026", title: "Pick your model with real numbers",
    highlights: [
      { title: "How accurate is each model?", text: "Models now shows a ranked chart of how many words out of 100 each speech model gets right, in meetings, everyday English and other languages. Your own dictation and meeting models are always on it, so you can see what switching would gain.", image: "whatsnew/accuracy.webp", open: "models" },
      { title: "Accuracy on every model", text: "Each speech model's row shows its three scores as bars, with the source and date. Models nobody has measured independently yet say so, rather than showing a guess.", open: "models" },
      { title: "Sort by what matters", text: "Sort the list by Recommended, Most accurate in meetings, or Smallest download.", open: "models" },
    ],
    fixes: [
      "Figures come from the Hugging Face Open ASR Leaderboard, which tests the original models. The copies Maatalu runs on your Mac can score slightly differently.",
    ],
  },
  {
    version: "0.3.5", month: "December 2026", title: "Only the voices that matter",
    highlights: [
      { title: "Rename speakers in place", text: "Click a name in the row above the transcript, or on any line, type and press Enter. Every line and the summary's action items change at once. A single line can also be moved to another speaker.", image: "whatsnew/rename.webp", open: "library" },
      { title: "Silence stays silent", text: "A small speech detector, built into Maatalu, now sends only the moments when someone is speaking to your speech model, in meetings and dictation. Pauses and room noise no longer turn into words you never said.", open: "meeting" },
      { title: "Voices near you, left out", text: "In a call, voices on your microphone that are much quieter than yours, like colleagues talking nearby, are left out. The people on the call come in through the meeting's audio, so none of their words are lost. Choose how strict in Settings → Privacy and storage → Meetings.", open: "settings:privacy" },
    ],
    fixes: [
      "Renaming a speaker or a note did nothing in the Mac app; it now works in place.",
      "Meeting lines are timed to the speech itself, not the silence around it.",
      "Deleting a note or a file now asks with a proper Mac dialog.",
    ],
  },
  {
    version: "0.3.4", month: "December 2026", title: "At home in your menu bar",
    highlights: [
      { title: "The listening pill", text: "A small pill floats at the bottom of your screen while Maatalu listens and writes, with a live level so you know it hears you. It never takes focus, so your words still land where you were typing.", image: "whatsnew/pill.webp", open: "settings:dictation" },
      { title: "Open at login, quietly", text: "Maatalu can start when you log in and wait in the menu bar, ready for your shortcut. Closing the window keeps it running; quit from the menu-bar icon or with ⌘Q.", image: "whatsnew/startup.webp", open: "settings:general" },
      { title: "Your Dock, your choice", text: "Keep Maatalu in the Dock, or let its icon appear only while the window is open. You can hide the menu-bar icon too.", open: "settings:general" },
      { title: "A soft tick", text: "A quiet sound when listening starts and stops. Turn it off in Settings → Dictation.", open: "settings:dictation" },
    ],
    fixes: [
      "Only one Maatalu runs at a time. Opening it again (even a copy still on the disk image) brings the running one forward.",
      "This What's new window, and the version history in Settings → About.",
    ],
  },
  {
    version: "0.3.3", month: "December 2026", title: "Your notes, and Ask by meaning",
    highlights: [
      { title: "Your notes and files on a meeting", text: "Type your own notes on any meeting and add files: an agenda, slides, a spreadsheet. Summaries and Ask read the text in them.", image: "whatsnew/notes.webp", open: "library" },
      { title: "Ask finds things by meaning", text: "On a Mac, Ask matches by meaning as well as words, using Apple's on-device language tools. “How much money is left?” finds “the budget is down to 40k”.", image: "whatsnew/ask.webp", open: "ask" },
      { title: "Updates, when you want them", text: "Once a day Maatalu checks GitHub for a newer version and offers the download. Nothing about you or your notes is sent.", open: "settings:about" },
    ],
  },
  {
    version: "0.3.2", month: "December 2026", title: "A clean quit",
    highlights: [{ title: "No more crash report when quitting", text: "Maatalu now releases its speech models before it closes." }],
  },
  {
    version: "0.3.1", month: "December 2026", title: "Signed, with a new icon",
    highlights: [{ title: "Ready to install", text: "A new icon for macOS 26, a proper drag-to-Applications window, and a build signed and notarised by Apple." }],
  },
  {
    version: "0.3.0", month: "December 2026", title: "Understand your meetings",
    highlights: [{ title: "Summaries and Ask", text: "One click turns a meeting into key points, decisions and action items. Ask questions of your whole Library and jump to the moment an answer came from.", open: "library" }],
  },
  {
    version: "0.2.0", month: "December 2026", title: "Meetings",
    highlights: [{ title: "Record a meeting", text: "Your microphone and the call's audio, transcribed live, with speakers told apart and a consent reminder before every recording.", open: "meeting" }],
  },
  {
    version: "0.1.0", month: "December 2026", title: "Dictate anywhere",
    highlights: [{ title: "Hold a key and talk", text: "Words appear in whatever app you're using, transcribed on your Mac by the model you choose.", open: "dictate" }],
  },
];

/** Compares "0.3.4"-style versions; negative when a is older. */
export function cmpVersion(a: string, b: string): number {
  const pa = a.split(".").map(Number), pb = b.split(".").map(Number);
  for (let i = 0; i < 3; i++) { const d = (pa[i] || 0) - (pb[i] || 0); if (d) return d; }
  return 0;
}
