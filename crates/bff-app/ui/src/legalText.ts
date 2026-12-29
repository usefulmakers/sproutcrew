import type { TermsSection } from "./termsText";

/** The Privacy Policy shown both offline inside the app and on sproutcrew.app/privacy
 *  (verified word-for-word by tests/legal.test.ts). */
export const PRIVACY_DATE = "December 29, 2026";

export const PRIVACY: TermsSection[] = [
  {
    heading: "Your project stays local; AI requests leave your Mac",
    paragraphs: [
      "SproutCrew stores projects, sources, results, conversations, project memory, usage records, and decision logs in this Mac’s application data folder. There is no SproutCrew account, built-in cloud sync, or SproutCrew inference server. Product analytics are off by default: if you explicitly opt in under Settings → Product analytics, the app keeps zero-identifier aggregate counts of workflow types, model families (with private custom-service model names redacted), and export formats, which you can inspect in full or clear at any time. Turning it off immediately deletes stored counts.",
      "When you start work or ask an AI question, the selected API service receives the brief and the context needed for that request. This may include source text, requirements, notes, previous results, and your question. OpenRouter receives requests and routes them to an inference provider. The service and provider’s own privacy and retention policies apply.",
      "To keep the list of models current, the app reads OpenRouter’s public list and asks each provider you saved a key for, and Claude Code or Codex if they are on your Mac, which models they offer. These requests contain nothing from your projects.",
      "You choose the service: OpenRouter, Anthropic, OpenAI, Google Gemini, xAI, DeepSeek, Kimi, or an AI service at an address you type. An address you type receives the same brief, sources and results as any other service, so use one you trust. It must use https, except for an app running on this Mac. If you choose a model that reads images, up to four picture sources are sent with the request.",
      "If you turn on web research for a project, the research step sends your brief and any note you write to that step, and never your files or other notes, to the AI service’s search tool, which sends search queries to its search provider. The step lists every page it used. A page is fetched and kept as a source only when you choose to add it.",
      "On the review board you can choose that AI providers keep nothing. Requests then go only to OpenRouter endpoints that state they do not store prompts or answers, and steps that cannot meet this are refused. This relies on what those providers state; SproutCrew cannot verify it.",
    ],
  },
  {
    heading: "API keys",
    paragraphs: [
      "Keys you paste into AI connections are checked with the selected service and saved under the sproutcrew service in macOS Keychain. The app reads the key when sending an authenticated request and does not intentionally put it in project logs or exports. Removing a key in the app deletes its Keychain item; revoke it with the provider to cancel it there.",
      "A Claude or ChatGPT plan is used through the Claude Code or Codex program you installed and signed in to yourself. For a step you approved on that plan, SproutCrew starts the program on this Mac and gives it the same brief, sources and results an API service would receive; the program sends them to Anthropic or OpenAI under your plan, and their policies apply. Shell command execution is blocked on both bridges; knowledge-work steps run read-only on Codex (note that Codex’s read-only sandbox may still permit local reads on this Mac, while Claude Code runs with restricted filesystem access). SproutCrew never reads, stores or changes that sign-in, and does not ask for cookies or login tokens.",
    ],
  },
  {
    heading: "Sources, memory, and exports",
    paragraphs: [
      "Adding a public URL fetches that page; its host sees the request. Files may be processed locally with the bundled document tools or macOS text recognition. Files and extracted text are stored as project snapshots. Memory notes are stored on this Mac and are sent with later AI requests: a project’s notes with that project’s requests, and notes you save for every project with every project’s requests. A template you import is read on this Mac for its fonts, colours, logo, headings and, if you ask for it, a short note on its writing style.",
      "Removing a memory note stops future use of it. It does not remove earlier results, request traces, or the decision log. Archived projects remain on disk. Exported copies and backups are separate from app data. To remove local data entirely, remove the relevant project folder and any exports or backups you made.",
    ],
  },
  {
    heading: "Sharing is your choice",
    paragraphs: [
      "Optional Notion or GitHub connectors receive the data you explicitly read or approve for writing. Reading a Notion page sends that page’s address to Notion with your integration key. Writing makes a new page or adds to the end of a page you choose, after you approve the exact text. Review the exact content and destination before sending. SproutCrew does not make an API key private from the service that authenticates it.",
      "Saving a result into a folder writes a new file there and never replaces one.",
    ],
  },
  {
    heading: "Logs and alerts",
    paragraphs: [
      "The app keeps the version and time you agreed to its terms on this Mac. It also keeps a small log on this Mac with errors, failed steps by kind, connection checks and the app version. It does not record your briefs, results, file names or keys. Nothing is sent unless you choose Export a log for a bug report in Settings and send the file yourself. Mac alerts, if you turn them on, never include your text, and include the project name only if you allow it.",
    ],
  },
  {
    heading: "Your rights, retention, and deletion",
    paragraphs: [
      "Because SproutCrew stores project data locally on your Mac and keeps no user accounts, you control retention and deletion directly: delete individual projects, clear your application data folder, remove API keys in Settings (which deletes them from macOS Keychain), or turn off Product analytics (which clears stored counts immediately).",
      "If you email a bug report to hello@sproutcrew.app, we keep that email only as long as needed to review the reported bug and maintain records. You may email hello@sproutcrew.app to request deletion of emails you sent us.",
    ],
  },
  {
    heading: "This website",
    paragraphs: [
      "The website sets no analytics or advertising cookies, has no user accounts, and serves its fonts and media locally. To understand overall visits and release downloads without tracking individuals, we use cookie-free Cloudflare Web Analytics for aggregate page visits and record aggregate, zero-IP download counts by release file and referring host. It is hosted by Cloudflare, which may process IP addresses and standard request information to operate and protect its network. Following an external link sends your browser to that service.",
      "If you submit a bug report or feature request through the website feedback page, we store the details you submit (including any optional reply email) and forward them to our issue tracker (Linear) to review and triage requests. Do not include API keys or confidential files. You may email hello@sproutcrew.app to request deletion of any feedback submission or email you sent us.",
    ],
  },
  {
    heading: "Bug reports and changes",
    paragraphs: [
      "SproutCrew is provided as-is without support. If you choose to report a bug by email, we receive only the details you send; do not include API keys or confidential source files. Contact hello@sproutcrew.app. We will update this policy as SproutCrew changes.",
    ],
  },
];

export type FaqItem = { id: string; topic: string; q: string; a: string };

/** Offline FAQs available inside SproutCrew under Settings -> Legal, Privacy & Help (and ⌘K). */
export const IN_APP_FAQS: FaqItem[] = [
  {
    id: "basics-1",
    topic: "Basics",
    q: "What does SproutCrew do?",
    a: "You describe a piece of work—such as a launch plan, case study, proposal/PRD, research brief, or memo—and add your files or URLs. SproutCrew plans the steps, one AI writes, and a different AI from another company checks the work. You approve the exact plan, models, permissions, and cost limit before anything runs, and get styled Word, PDF, PowerPoint, and Excel deliverables at the end.",
  },
  {
    id: "basics-sample",
    topic: "Basics",
    q: "Can I try SproutCrew without an API key?",
    a: "Yes. Choose Explore sample project from the empty Board, Projects screen, or ⌘K Command Palette. It creates a complete 4-step Launch Plan offline with zero API calls so you can inspect the workflow, second check, and real Word, PDF, PowerPoint, and Excel exports immediately.",
  },
  {
    id: "support-policy",
    topic: "Support & Legal",
    q: "Is support offered, and how do I report a bug?",
    a: "No customer or technical support is offered right now. SproutCrew is provided as-is and at your own risk. You can file bugs or export a redacted bug-report log under Settings → About → Export a log for a bug report and email hello@sproutcrew.app (never include API keys or confidential files). Bugs are reviewed and fixed at the maker's discretion on an as-possible basis with no guaranteed response time.",
  },
  {
    id: "legal-risk",
    topic: "Support & Legal",
    q: "Who is responsible for AI output, costs, and provider terms?",
    a: "You are. AI output, numbers, spreadsheet formulas, and generated prototypes can be wrong and are not professional advice. Checking that your AI provider allows your usage (including using a Claude or ChatGPT plan via Claude Code or Codex) and monitoring provider billing are solely your responsibility.",
  },
  {
    id: "deliverables",
    topic: "Deliverables",
    q: "What files do I get at the end?",
    a: "Word (.docx) with proportional styled tables, callouts, and embedded high-DPI charts; typeset PDF via Typst with vector SVG charts; structured PowerPoint (.pptx) decks with multi-row tables, native charts, and speaker notes; and Excel (.xlsx) workbooks with typed currency/percent cells, live app-owned =SUM() totals, and native charts.",
  },
  {
    id: "workflow-edit",
    topic: "Workflows",
    q: "Can I edit the workflow steps before approving?",
    a: "Yes. On the Plan & work tab under Shape the workflow, you can reorder steps (↑/↓), edit any step's title, owner role, or instructions, toggle steps on or off, or add new steps. Saving changes clears the old approval so you approve the exact updated plan before anything runs.",
  },
  {
    id: "models-plans",
    topic: "Models & Plans",
    q: "Which AI services and plans can I connect?",
    a: "OpenRouter (default paid pair: Claude Sonnet 5.5 writing + Mistral Small checking, with a $5 default project cap), direct keys for Anthropic, OpenAI, Google Gemini, xAI, DeepSeek, or Kimi, any OpenAI-compatible local/hosted endpoint (such as Ollama), or your own signed-in Claude Code / Codex CLI plan.",
  },
  {
    id: "models-new",
    topic: "Models & Plans",
    q: "A new model came out, or the picker says Signed out. What do I do?",
    a: "Opening the picker asks each connected service which models it offers, so a new one usually shows the same day; recent OpenRouter models are under New on OpenRouter. A plan's models come from Claude Code or Codex on your Mac, so update that program if a new one is missing. Signed out means that program has no sign-in: open Terminal, run claude and follow its sign-in, or run codex login, then come back. Steps on other services are not affected.",
  },
  {
    id: "capabilities",
    topic: "Skills, Templates & Data",
    q: "What skills, templates, and data analytics are built into SproutCrew?",
    a: "SproutCrew ships with five built-in knowledge-work skills (Executive deck, Financial model, Consulting memo, Data analysis, and Product spec & PRD) that work with every connected AI model without extra installs, six curated Word/PDF/PowerPoint starter templates under Sources → Template, and a native local CSV/Excel analytics engine that computes exact sums, means, medians, ranges, and category rollups automatically on import (and on demand via Analyze under Sources) with zero AI calls.",
  },
  {
    id: "memory",
    topic: "Memory & Templates",
    q: "How do I stop the crew from guessing my product facts wrong?",
    a: "Open Memory in the sidebar and use the Product facts, Audience & pricing, or Voice & formatting starters. Workspace notes are sent to every project automatically; project-specific instructions live under each project's Sources → Instructions tab and win where they disagree.",
  },
  {
    id: "privacy-keys",
    topic: "Privacy & Security",
    q: "Where are my files and API keys kept, and how do I delete projects?",
    a: "Projects, sources, and exports stay locally on your Mac. You can archive any project to hide it without losing files, or click Delete (or Delete all archived) on the Projects screen to permanently delete project folders from this Mac after confirming. API keys stay in macOS Keychain under the sproutcrew service. Nothing leaves your Mac except requests to the AI providers you connect and any Notion/GitHub writes you explicitly approve. Product analytics are off by default, store zero identifiers when enabled, can be inspected in full under Settings → Product analytics, and wipe immediately when turned off.",
  },
  {
    id: "troubleshooting",
    topic: "Troubleshooting",
    q: "What if a step stops, hits a limit, or fails?",
    a: "SproutCrew stops safely without switching models behind your back. Open the stopped item on the Board or project page to see the plain-English reason, then raise the limit in Usage & limits, choose another model, or press Try again.",
  },
];
