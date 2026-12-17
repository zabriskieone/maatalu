// Typed calls into the Rust side (src-tauri/src/lib.rs).
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type Modifier = "control" | "option" | "shift" | "command" | "fn";
export interface Shortcut { modifiers: Modifier[]; key: string }
export type PasteMethod = "pasteRestore" | "type" | "copyOnly";
export interface Settings {
  shortcut: Shortcut;
  mode: "hold" | "toggle";
  paste: { default: PasteMethod; apps: Record<string, PasteMethod> };
  cleanup: { removeFillers: boolean; fixPunctuation: boolean; customWords: string[] };
  language: string;
  dictationModel: string;
  meetingModel: string;
  summaryEngine: string;
  aiModels: Record<string, string>;
  localUrl: string;
  openAtLogin: boolean;
  showInMenuBar: boolean;
  dockIcon: boolean;
  listeningPill: boolean;
  sounds: boolean;
  theme: "light" | "dark" | "automatic";
  keepHistoryDays: number;
  meetingAudio: "both" | "micOnly" | "systemOnly";
  keepMeetingAudio: boolean;
  labelSpeakers: boolean;
  nearbyVoices: "keep" | "gentle" | "standard" | "strict";
  checkUpdates: boolean;
}
export type Kind = "speech" | "speakers" | "helper" | "summary" | "cloud";
export interface ModelView {
  id: string; name: string; kind: Kind; family: string; parameters: string; languages: string[];
  sizeBytes: number; live: boolean; speakers: boolean; translate: boolean; detectsLanguage: boolean;
  license: string; description: string; engine: string; curated: boolean; recommended: boolean;
  download: { url: string; filename: string; sha256: string | null } | null;
  installed: boolean; runsHere: boolean;
  accuracy?: Accuracy | null;
}
/** Word error rates (%) from the Open ASR Leaderboard. Lower is better. */
export interface Accuracy { leaderboardName: string; measuredOnFullSize: boolean; meetings?: number | null; english?: number | null; otherLanguages?: number | null }
export interface AccuracySource { source: string; url: string; read: string }
export interface SystemInfo {
  platform: "mac" | "windows"; memoryGb: number; appleSilicon: boolean; version: string; firstRun?: boolean;
  recommendation: { dictation: string; meetings: string; summaries: string };
}
export interface Check { ok: boolean; problem: string | null; note: string | null }
export interface Dictation { id: string; text: string; app: string; at: number; model: string; durationMs: number }
export interface Progress { id: string; received: number; total: number; done: boolean; error: string | null }
export type Outcome = "pasted" | "typed" | "copied" | "failed" | "needsPermission";
export interface DictationEvent { state: "listening" | "transcribing" | "done" | "error"; text?: string; outcome?: Outcome; message?: string; app?: string }
export type NoteSource = "dictation" | "importedAudio" | "importedText" | "meeting";
export interface Segment { startMs: number; endMs: number; speaker?: string; text: string }
export interface Item { text: string; atMs?: number; owner?: string }
export interface Summary { overview: string; points: Item[]; decisions: Item[]; actions: Item[]; engine: string; created: number }
export interface Note { id: string; title: string; source: NoteSource; created: number; durationMs: number; model: string; fileName: string; audio: string; summary?: Summary; myNotes?: string; attachments?: Attachment[]; segments: Segment[] }
export interface Attachment { file: string; name: string; added: number; bytes: number; text?: string }
export interface Update { version: string; page: string; download: string | null }
export interface AiStatus { engine: string; ready: boolean; detail: string; cloud: boolean; hasKey: Record<string, boolean>; appleAvailable: boolean | null; claudeModels: [string, string][] }
export interface Passage { noteId: string; noteTitle: string; created: number; startMs: number; endMs: number; timed: boolean; text: string; score: number; label?: string }
export interface Answer { question: string; answer: string | null; engine: string | null; passages: Passage[]; cited: number[]; problem: string | null; byMeaning: boolean }
export interface SummaryProgress { id: string; step: number; steps: number }
export interface MeetingState { state: "recording" | "paused" | "finishing" | "saved" | "error"; message?: string; noteId?: string; mic: boolean; system: boolean; systemProblem?: string }
export interface LiveSegment { track: "mic" | "system"; startMs: number; endMs: number; text: string }
export interface Levels { mic: number; system: number; elapsedMs: number; paused: boolean }
export interface ImportProgress { file: string; done: number; finished: boolean; error: string | null; noteId: string | null }
export interface CustomModel { id: string; name: string; sizeBytes: number }

/** True inside the Maatalu app; false in a plain browser (npm run dev without Tauri). */
export const inApp = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export const api = {
  systemInfo: () => invoke<SystemInfo>("system_info"),
  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) => invoke<void>("save_settings", { settings }),
  checkShortcut: (shortcut: Shortcut) => invoke<Check>("check_shortcut", { shortcut }),
  displayShortcut: (shortcut: Shortcut) => invoke<string>("display_shortcut", { shortcut }),
  listModels: () => invoke<ModelView[]>("list_models"),
  accuracySource: () => invoke<AccuracySource>("accuracy_source"),
  downloadModel: (id: string) => invoke<void>("download_model", { id }),
  deleteModel: (id: string) => invoke<void>("delete_model", { id }),
  recentDictations: (limit: number) => invoke<Dictation[]>("recent_dictations", { limit }),
  cleanText: (text: string) => invoke<string>("clean_text", { text }),
  toggleDictation: () => invoke<void>("toggle_dictation"),
  micLevel: () => invoke<number>("mic_level"),
  preloadModel: () => invoke<void>("preload_model"),
  libraryList: () => invoke<Note[]>("library_list"),
  libraryDelete: (id: string) => invoke<void>("library_delete", { id }),
  libraryRename: (id: string, title: string) => invoke<void>("library_rename", { id, title }),
  importFiles: (paths: string[], model?: string, language?: string) => invoke<void>("import_files", { paths, model, language }),
  importModel: (path: string) => invoke<string>("import_model", { path }),
  customModels: () => invoke<CustomModel[]>("custom_models"),
  deleteCustomModel: (id: string) => invoke<void>("delete_custom_model", { id }),
  writeTextFile: (path: string, text: string) => invoke<void>("write_text_file", { path, text }),
  startMeeting: (title: string, consent: boolean) => invoke<void>("start_meeting", { title, consent }),
  pauseMeeting: (paused: boolean) => invoke<void>("pause_meeting", { paused }),
  stopMeeting: () => invoke<void>("stop_meeting"),
  meetingLevels: () => invoke<Levels | null>("meeting_levels"),
  hasSpeakerModel: () => invoke<boolean>("has_speaker_model"),
  renameSpeaker: (id: string, from: string, to: string) => invoke<Note>("library_rename_speaker", { id, from, to }),
  setSpeaker: (id: string, index: number, speaker: string) => invoke<Note>("library_set_speaker", { id, index, speaker }),
  recordingPath: (file: string) => invoke<string>("recording_path", { file }),
  printPage: () => invoke<void>("print_page"),
  aiStatus: () => invoke<AiStatus>("ai_status"),
  setApiKey: (provider: string, key: string) => invoke<AiStatus>("set_api_key", { provider, key }),
  testAi: () => invoke<string>("test_ai"),
  summarizeNote: (id: string) => invoke<Note>("summarize_note", { id }),
  clearSummary: (id: string) => invoke<void>("clear_summary", { id }),
  askLibrary: (question: string, noteId?: string | null) => invoke<Answer>("ask_library", { question, noteId: noteId ?? null }),
  setNotes: (id: string, text: string) => invoke<Note>("note_set_notes", { id, text }),
  addFiles: (id: string, paths: string[]) => invoke<Note>("note_add_files", { id, paths }),
  removeFile: (id: string, file: string) => invoke<Note>("note_remove_file", { id, file }),
  openFile: (id: string, file: string) => invoke<void>("note_open_file", { id, file }),
  checkUpdate: () => invoke<Update | null>("check_update"),
};

export const onProgress = (f: (p: Progress) => void): Promise<UnlistenFn> => listen<Progress>("download-progress", (e) => f(e.payload));
export const onDictation = (f: (e: DictationEvent) => void): Promise<UnlistenFn> => listen<DictationEvent>("dictation", (e) => f(e.payload));
export const onMeeting = (f: (s: MeetingState) => void): Promise<UnlistenFn> => listen<MeetingState>("meeting-state", (e) => f(e.payload));
export const onSegment = (f: (s: LiveSegment) => void): Promise<UnlistenFn> => listen<LiveSegment>("meeting-segment", (e) => f(e.payload));
export const onNavigate = (f: (route: string) => void): Promise<UnlistenFn> => listen<string>("navigate", (e) => f(e.payload));
export const onSummary = (f: (p: SummaryProgress) => void): Promise<UnlistenFn> => listen<SummaryProgress>("summary-progress", (e) => f(e.payload));
export const onImport = (f: (p: ImportProgress) => void): Promise<UnlistenFn> => listen<ImportProgress>("import-progress", (e) => f(e.payload));

/** "1:05" or "1:02:03" from milliseconds. */
export const fmtTime = (ms: number) => {
  const s = Math.floor(ms / 1000), h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), r = String(s % 60).padStart(2, "0");
  return h ? `${h}:${String(m).padStart(2, "0")}:${r}` : `${m}:${r}`;
};
export const noteText = (n: Note) => n.segments.map((s) => (s.speaker ? `${s.speaker}: ` : "") + s.text).join("\n\n");

export const fmtSize = (b: number) => (!b ? "—" : b >= 1e9 ? `${(b / 1e9).toFixed(1)} GB` : `${Math.round(b / 1e6)} MB`);
