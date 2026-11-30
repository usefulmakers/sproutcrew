/** The terms a person agrees to before using the app, the same words as sproutcrew.app/terms (a test checks that
 *  the page has every paragraph). A new version is agreed to again: the app keeps the version that was accepted. */
export const TERMS_VERSION = "2026-11-28";
export const TERMS_DATE = "November 28, 2026";

export type TermsSection = { heading: string; paragraphs: string[] };

export const TERMS: TermsSection[] = [
  {
    heading: "About these terms",
    paragraphs: [
      "These terms cover the SproutCrew Mac app and the sproutcrew.app website, provided by Nitish Prasad and any successor entity he establishes to operate SproutCrew (together, “the maker”). The app asks you to agree to these terms before you use it. By agreeing, or by using the app or the website, you accept these terms.",
      "You must be at least 18 years old (or the age of legal majority where you live) and legally able to enter into a binding agreement to use SproutCrew.",
    ],
  },
  {
    heading: "Use at your own risk and beta status",
    paragraphs: [
      "You use SproutCrew entirely at your own risk. SproutCrew is a beta product. Features may change, fail, produce errors, or be withdrawn at any time without notice. Keep independent backups of all important files and work. You receive a limited, revocable, non-transferable permission to use the app for your own work; this does not grant ownership of its source code, trademarks, or branding.",
      "Use the app lawfully and only with content, accounts, and tools you have the right to use. Do not share someone else’s credentials. You are solely responsible for the requests, sources, local folders, third-party skills, MCP servers, and external destinations you choose, and for every plan and action you approve.",
    ],
  },
  {
    heading: "No support or maintenance",
    paragraphs: [
      "SproutCrew is provided with no support, maintenance, uptime, or update obligation of any kind. As of now, no customer or technical support is offered.",
      "You may report bugs or errors by email or through the public issue tracker, and they may be reviewed or fixed solely at the maker’s discretion on an as-possible, best-effort basis, with no guarantee of response time, resolution, or future releases.",
    ],
  },
  {
    heading: "AI providers and their terms",
    paragraphs: [
      "SproutCrew does not provide AI models. It sends your approved work to the AI services you connect: an API account such as OpenRouter, your own AI service, or a Claude or ChatGPT plan through the Claude Code or Codex program you installed and signed in to yourself. For a plan, SproutCrew starts that program on this Mac for each approved step. It never sees, stores, or changes your sign-in.",
      "Each provider has its own terms, usage policies, and plan limits, and they can change. You are solely responsible for reading them and for making sure your use of each service through SproutCrew is allowed, including whether your provider permits its plan to be used by another app or for automated work. If you are not sure, ask the provider or use an API key instead.",
      "A provider may limit, suspend, or close your account, change what your plan includes, or charge you. SproutCrew and its maker are not responsible for any action a provider takes, for any charge it makes, or for any loss that follows from it.",
      "SproutCrew is not affiliated with, endorsed by, or sponsored by Anthropic, OpenAI, OpenRouter, or any other provider. Their names identify their services only.",
    ],
  },
  {
    heading: "Costs",
    paragraphs: [
      "A free SproutCrew app does not mean free AI inference. Free model offers have limits and can change. Token allowances and spending limits in the app are convenience controls, not a guarantee of a maximum charge. You are solely responsible for your provider’s billing and its controls.",
    ],
  },
  {
    heading: "Your content, AI output, and local actions",
    paragraphs: [
      "SproutCrew does not claim ownership of your source material or generated work. Rights to AI output also depend on your provider agreement and applicable law. AI output—including documents, presentations, spreadsheet formulas, charts, and generated code or prototypes—may be inaccurate, incomplete, biased, insecure, or similar to someone else’s work. A model checking another model is not proof of correctness. Review all facts, numbers, formulas, quotations, code, rights, and final wording before relying on or sharing output.",
      "Nothing produced by SproutCrew or any connected AI model is legal, financial, tax, medical, or other professional advice, and the app is not a substitute for qualified professional judgment.",
      "Approving a plan permits its AI requests. Optional external writes require the app’s content and destination approval. Review each approval carefully. Stopping work cannot recall a request already sent or guarantee that the provider will not bill it. Running generated code previews, writing to local folders, attaching third-party skills or MCP servers, and invoking local CLI bridges (Claude Code or Codex) occur on your Mac at your own risk.",
    ],
  },
  {
    heading: "No warranty",
    paragraphs: [
      "The app and the website are provided “as is” and “as available”, with all faults and without warranties of any kind, express, implied, or statutory, including warranties of merchantability, fitness for a particular purpose, accuracy, security, quiet enjoyment, and non-infringement.",
    ],
  },
  {
    heading: "Limitation of liability",
    paragraphs: [
      "To the fullest extent permitted by law, SproutCrew and its maker are not liable for any damages arising from or related to the app, the website, AI output, local files, third-party skills or tools, or any provider, including direct, indirect, incidental, special, consequential, exemplary, or punitive damages, and loss of data, work, profits, revenue, money, goodwill, or account access, even if advised that such damages were possible.",
      "Where liability cannot be excluded by law, total aggregate liability for all claims is limited to the amount you paid for the app in the twelve months before the claim. The beta is free.",
    ],
  },
  {
    heading: "Your responsibility for claims",
    paragraphs: [
      "You agree to defend, indemnify, and hold harmless SproutCrew and its maker from any claims, damages, losses, liabilities, and expenses (including reasonable attorneys’ fees) arising from your use of the app or website, your content, your local or external actions, or your breach of these terms or any AI provider’s terms.",
    ],
  },
  {
    heading: "Governing law, venue, and export compliance",
    paragraphs: [
      "These terms and any dispute arising from or relating to SproutCrew or the website are governed by the laws of the State of Washington, United States, without regard to conflict-of-law principles. Any legal action or proceeding must be brought exclusively in the state or federal courts located in King County, Washington, and you consent to the personal jurisdiction and venue of those courts.",
      "You represent that you are not located in an embargoed country or on any U.S. government restricted-party list, and you agree to comply with all applicable export-control and sanctions laws.",
    ],
  },
  {
    heading: "Third-party software and changes",
    paragraphs: [
      "The app includes third-party software governed by its own licenses. Notices are available in Settings → About → Open-source licenses. Word exports use docx-rs, Excel exports use rust_xlsxwriter, PowerPoint exports use PptxGenJS, charts use resvg, and PDFs use the bundled Typst helper.",
      "These terms may change. The date above identifies the version. When they change, the app asks you to agree again before you go on using it.",
      "Nothing in these terms excludes rights or liabilities that applicable law does not allow to be excluded. If any part of these terms cannot be enforced, the rest remains in full effect.",
    ],
  },
];
