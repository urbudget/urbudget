import { useEffect, useState } from "react";
import { Copy, LoaderCircle, X } from "lucide-react";
import { errorText } from "../format";
import type { Budget } from "../types";
import type { Saved } from "../useBudget";
import { BusySpinner, SlowSpinner, keepPage, keptPage, usePageData, useToast } from "../ui";
import { assistant, type Model, type Provider, type Status } from "./api";
import "./assistant.css";
import { msg, t } from "../i18n";

const SERVICES: [Provider, string][] = [
  ["chatgpt", msg("ChatGPT plan (sign in)")],
  ["openai", msg("OpenAI API key")],
  ["anthropic", msg("Anthropic API key (Claude)")],
  ["custom", msg("Another AI service (OpenAI-compatible)")],
  ["local", msg("Your own model (Ollama, LM Studio…)")],
];
/** Ollama's address, as an example of what to type, and another service's. */
const LOCAL_EXAMPLE = "http://localhost:11434/v1";
const SERVICE_EXAMPLE = "https://api.example.com/v1";
/** The most a note holds; the core cuts a longer one short. */
const NOTE = 200;

/**
 * The budget's notes for the assistant: each with a way to remove it, and a field to add one.
 * The whole list is saved each time (`assistant_notes_commit`): one undo step, like any other
 * edit, and nothing when the list is as it was (a note that's already there).
 */
function Notes({ budget, saved }: { budget: Budget; saved: Saved }) {
  const toast = useToast();
  const notes = budget.assistantNotes ?? [];
  const [note, setNote] = useState("");
  const [busy, setBusy] = useState(false);
  /** Saves the list; says whether it was kept. */
  const save = async (wanted: string[]) => {
    setBusy(true);
    try {
      await saved.commit("assistant_notes_commit", { notes: wanted });
      return true;
    } catch (e) {
      toast({ message: errorText(e), tone: "error" });
      return false;
    } finally {
      setBusy(false);
    }
  };
  return (
    <section className="panel assistant-settings">
      <h2>{t("Notes for the assistant")}</h2>
      <p className="help">
        {t("Short notes the assistant keeps for this budget and gets with every message. It adds one when you ask it to remember something.")}
      </p>
      {notes.length === 0 ? (
        <p className="help">{t("No notes yet.")}</p>
      ) : (
        <ul className="assistant-notes">
          {notes.map((text) => (
            <li key={text}>
              <span dir="auto">{text}</span>
              <button
                className="icon-button"
                aria-label={t("Remove note")}
                title={t("Remove note")}
                disabled={busy}
                onClick={() => void save(notes.filter((kept) => kept !== text))}
              >
                <X size={14} />
              </button>
            </li>
          ))}
        </ul>
      )}
      <form
        className="assistant-key assistant-note-add"
        onSubmit={(e) => {
          e.preventDefault();
          const text = note.trim();
          if (!text || busy) return;
          void save([...notes, text]).then((kept) => kept && setNote(""));
        }}
      >
        <input aria-label={t("Add a note")} placeholder={t("Add a note")} maxLength={NOTE} value={note} onChange={(e) => setNote(e.target.value)} />
        <button className="primary" disabled={!note.trim() || busy}>
          <BusySpinner busy={!!busy} /> {t("Add a note")}
        </button>
      </form>
    </section>
  );
}

/**
 * Settings › Assistant: which service it uses, privacy, conversations, the notes it keeps for the
 * open budget (when the page is given the budget and a way to change it), and (on a computer)
 * other AI apps.
 */
export function AssistantSettings({
  budget,
  saved,
}: {
  budget?: Budget;
  saved?: Saved;
} = {}) {
  const toast = useToast();
  // The assistant's settings as the panel last read them (ui/page.tsx): the page opens on them,
  // reading them again in place.
  const [status, setStatusNow] = useState<Status | null>(() => keptPage<Status>("assistantStatus", "") ?? null);
  const setStatus = (next: Status | null) => {
    if (next) keepPage("assistantStatus", "", next);
    setStatusNow(next);
  };
  // The service's models, kept for each service as it's reached: its server's address, the
  // ChatGPT account, or whether a key is in, so another of these never shows this one's list.
  // Read again each time the page opens, as the service's list can change.
  const reachedAs = status && [
    status.provider,
    status.localAddress ?? "",
    ...(status.provider === "custom" ? [status.customAddress ?? ""] : []),
    status.account?.sub ?? "",
    status.provider === "openai" ? status.hasOpenaiKey : status.provider === "anthropic" ? status.hasAnthropicKey : false,
  ];
  const connected = !!(status?.connected ?? status?.ready);
  const listed = usePageData<Model[]>("assistantModels", reachedAs, connected ? () => assistant.models() : null, [], { service: true });
  const models = (connected && listed.data) || [];
  const [key, setKey] = useState("");
  const [address, setAddress] = useState("");
  // Another service's address as typed; until then, the one it had.
  const [service, setService] = useState<string | null>(null);
  const [named, setNamed] = useState("");
  const [busy, setBusy] = useState("");
  const [confirmDelete, setConfirmDelete] = useState(false);
  const fail = (e: unknown) => toast({ message: errorText(e), tone: "error" });
  const run = async (label: string, work: () => Promise<Status | void>) => {
    setBusy(label);
    try {
      const next = await work();
      if (next) setStatus(next);
    } catch (e) {
      fail(e);
      setStatus(await assistant.status().catch(() => status));
    } finally {
      setBusy("");
    }
  };
  useEffect(() => {
    void assistant.status().then(setStatus).catch(fail);
  }, []);
  if (!status)
    return (
      <section className="panel">
        <h2>{t("Assistant")}</h2>
        <SlowSpinner label={t("Assistant")} />
      </section>
    );
  const local = status.provider === "local";
  const custom = status.provider === "custom";
  const serviceAddress = service ?? status.customAddress ?? "";
  const keyed = status.provider === "openai" || status.provider === "anthropic";
  const hasKey = status.provider === "openai" ? status.hasOpenaiKey : status.hasAnthropicKey;
  const config = JSON.stringify(status.mcp.config, null, 2);
  return (
    <>
      <section className="panel assistant-settings">
        <h2>{t("Assistant")}</h2>
        <p className="help">
          {t("It answers questions about your budget, reads the files you attach, and proposes changes. Nothing changes until you apply it.")}
        </p>
        <div className="setting-list">
          <div className="setting-row">
            <span>
              <strong>{t("Service")}</strong>
              <small>
                {local
                  ? t("A model you run yourself, on this computer or your network. Nothing goes to an AI company.")
                  : custom
                    ? t("Any AI service that works with OpenAI's API. Its company bills you, and your key is sent only to this address.")
                    : t("Your ChatGPT Plus or Pro plan, or your own API key, pays for the assistant.")}
              </small>
            </span>
            <select
              aria-label={t("Service")}
              value={status.provider}
              disabled={!!busy}
              onChange={(e) => void run("provider", () => assistant.settings({ provider: e.target.value as Provider }))}
            >
              {SERVICES.map(([id, label]) => (
                <option key={id} value={id}>
                  {t(label)}
                </option>
              ))}
            </select>
          </div>

          {local ? (
            <div className="setting-row">
              <span>
                <strong>{t("Server address")}</strong>
                <small>
                  {status.ready
                    ? t("Connected to {address}.", { address: status.localAddress ?? "" })
                    : t("Where Ollama, LM Studio or a similar server answers. Choose a model that can use tools, with a context of at least 32K tokens.")}
                </small>
              </span>
              {status.ready ? (
                <button
                  className="secondary"
                  disabled={!!busy}
                  onClick={() => {
                    setAddress(status.localAddress ?? "");
                    void run("forget", () => assistant.forgetKey("local"));
                  }}
                >
                  {t("Change address")}
                </button>
              ) : (
                <form
                  className="assistant-key"
                  onSubmit={(e) => {
                    e.preventDefault();
                    void run("key", () => assistant.setKey("local", address));
                  }}
                >
                  <input
                    aria-label={t("Server address")}
                    placeholder={LOCAL_EXAMPLE}
                    value={address}
                    onChange={(e) => setAddress(e.target.value)}
                    autoComplete="off"
                    spellCheck={false}
                    dir="ltr"
                  />
                  <button className="primary" disabled={!address.trim() || !!busy}>
                    <BusySpinner busy={busy === "key"} /> {t("Connect")}
                  </button>
                </form>
              )}
            </div>
          ) : custom ? (
            connected ? (
              <div className="setting-row">
                <span>
                  <strong>{t("API key")}</strong>
                  <small>
                    {t("Connected to {address}.", { address: status.customAddress ?? "" })}{" "}
                    {status.storage ? t("Saved in {storage}.", { storage: status.storage }) : t("Saved until the app closes.")}
                  </small>
                </span>
                <button className="secondary" disabled={!!busy} onClick={() => void run("forget", () => assistant.forgetKey("custom"))}>
                  {t("Remove key")}
                </button>
              </div>
            ) : (
              <form
                className="assistant-service"
                onSubmit={(e) => {
                  e.preventDefault();
                  void run("key", async () => {
                    const next = await assistant.setKey("custom", key, { address: serviceAddress, model: named });
                    setKey("");
                    setNamed("");
                    setService(null);
                    return next;
                  });
                }}
              >
                <label className="setting-row">
                  <span>
                    <strong>{t("Service address")}</strong>
                  </span>
                  <input
                    placeholder={SERVICE_EXAMPLE}
                    value={serviceAddress}
                    onChange={(e) => setService(e.target.value)}
                    autoComplete="off"
                    spellCheck={false}
                    dir="ltr"
                  />
                </label>
                <label className="setting-row">
                  <span>
                    <strong>{t("API key")}</strong>
                  </span>
                  <input type="password" value={key} onChange={(e) => setKey(e.target.value)} autoComplete="off" dir="ltr" />
                </label>
                <label className="setting-row">
                  <span>
                    <strong>{t("Model name (optional)")}</strong>
                    <small>{t("Needed only if the service doesn't list its models.")}</small>
                  </span>
                  <input value={named} onChange={(e) => setNamed(e.target.value)} autoComplete="off" spellCheck={false} dir="ltr" />
                </label>
                <button className="primary" disabled={!serviceAddress.trim() || !key.trim() || !!busy}>
                  <BusySpinner busy={busy === "key"} /> {t("Connect")}
                </button>
              </form>
            )
          ) : !keyed ? (
            <div className="setting-row">
              <span>
                <strong>{t("ChatGPT account")}</strong>
                <small>
                  {status.ready
                    ? `${
                        status.account?.email ? t("Signed in as {email}.", { email: status.account.email }) : t("Signed in.")
                      } ${status.storage ? t("The sign-in is kept in {storage}.", { storage: status.storage }) : t("You'll sign in again next time.")}`
                    : t("Opens your browser to sign in, then comes back here.")}
                </small>
              </span>
              {status.ready ? (
                <button className="secondary" disabled={!!busy} onClick={() => void run("out", assistant.signOut)}>
                  {t("Sign out")}
                </button>
              ) : busy === "in" ? (
                <button className="secondary" onClick={() => void assistant.cancelSignIn()}>
                  <LoaderCircle size={14} className="spin" /> {t("Cancel sign-in")}
                </button>
              ) : (
                <button className="primary" disabled={!!busy} onClick={() => void run("in", assistant.signIn)}>
                  {t("Continue with ChatGPT")}
                </button>
              )}
            </div>
          ) : (
            <div className="setting-row">
              <span>
                <strong>{t("API key")}</strong>
                <small>
                  {hasKey
                    ? status.storage
                      ? t("Saved in {storage}.", { storage: status.storage })
                      : t("Saved until the app closes.")
                    : t("Create one in your {provider} account. Usage is billed there.", {
                        provider: status.provider === "openai" ? "OpenAI" : "Anthropic",
                      })}
                </small>
              </span>
              {hasKey ? (
                <button className="secondary" disabled={!!busy} onClick={() => void run("forget", () => assistant.forgetKey(status.provider))}>
                  {t("Remove key")}
                </button>
              ) : (
                <form
                  className="assistant-key"
                  onSubmit={(e) => {
                    e.preventDefault();
                    void run("key", async () => {
                      const next = await assistant.setKey(status.provider, key);
                      setKey("");
                      return next;
                    });
                  }}
                >
                  <input
                    type="password"
                    aria-label={t("API key")}
                    placeholder={status.provider === "openai" ? "sk-…" : "sk-ant-…"}
                    value={key}
                    onChange={(e) => setKey(e.target.value)}
                    autoComplete="off"
                  />
                  <button className="primary" disabled={!key.trim() || !!busy}>
                    <BusySpinner busy={busy === "key"} /> {t("Save key")}
                  </button>
                  <button
                    type="button"
                    className="link-button"
                    onClick={() => void assistant.open(status.provider === "openai" ? "openaiKeys" : "anthropicKeys")}
                  >
                    {t("Get a key")}
                  </button>
                </form>
              )}
            </div>
          )}

          <div className="setting-row">
            <span>
              <strong>{t("Model")}</strong>
              <small>
                {local
                  ? status.ready
                    ? t("The list comes from your server.")
                    : t("Connect to your server to choose.")
                  : custom
                    ? t("Choose one that can use tools, with a context of at least 32K tokens.")
                    : connected
                      ? t("The list comes from your account.")
                      : t("Sign in or add a key to choose.")}
              </small>
            </span>
            <select
              aria-label={t("Model")}
              value={status.model ?? ""}
              disabled={!connected || !!busy}
              onChange={(e) => void run("model", () => assistant.settings({ model: e.target.value }))}
            >
              <option value="" disabled={custom}>
                {custom ? t("Choose a model") : models[0] && status.provider !== "anthropic" ? t("Default ({model})", { model: models[0].name }) : t("Default")}
              </option>
              {models.map((m) => (
                <option key={m.id} value={m.id}>
                  {m.name}
                </option>
              ))}
            </select>
          </div>

          <label className="setting-row toggle">
            <span>
              <strong>{t("Share memos")}</strong>
              <small>{t("Dates, payees, amounts and categories are always shared when the assistant looks something up.")}</small>
            </span>
            <input
              type="checkbox"
              role="switch"
              checked={status.shareMemos}
              onChange={(e) => void run("memos", () => assistant.settings({ shareMemos: e.target.checked }))}
            />
          </label>
          <label className="setting-row toggle">
            <span>
              <strong>{t("Keep conversations")}</strong>
              <small>{t("Saved with each budget's files on this computer. When off, they're forgotten when the app closes.")}</small>
            </span>
            <input
              type="checkbox"
              role="switch"
              checked={status.keepHistory}
              onChange={(e) => void run("keep", () => assistant.settings({ keepHistory: e.target.checked }))}
            />
          </label>
          <div className="setting-row">
            <span>
              <strong>{t("Conversations and attachments")}</strong>
              <small>{t("For the open budget.")}</small>
            </span>
            {confirmDelete ? (
              <span className="assistant-key">
                <button className="secondary" onClick={() => setConfirmDelete(false)}>
                  {t("Cancel")}
                </button>
                <button
                  className="danger"
                  onClick={() =>
                    void run("delete", async () => {
                      await assistant.deleteAll();
                      setConfirmDelete(false);
                      toast({ message: t("Deleted the assistant's conversations and attachments.") });
                    })
                  }
                >
                  {t("Delete all")}
                </button>
              </span>
            ) : (
              <button className="secondary" onClick={() => setConfirmDelete(true)}>
                {t("Delete all conversations")}
              </button>
            )}
          </div>
          {status.provider === "chatgpt" && (
            <div className="setting-row">
              <span>
                <strong>{t("Usage")}</strong>
                <small>{t("Counts toward your ChatGPT plan, like using ChatGPT. You can set a limit for UrBudget in ChatGPT.")}</small>
              </span>
              <button className="secondary" onClick={() => void assistant.open("usage")}>
                {t("Manage usage")}
              </button>
            </div>
          )}
        </div>
      </section>

      {budget && saved && <Notes budget={budget} saved={saved} />}

      <section className="panel assistant-settings" data-search-anchor="settings.aiConnectors">
        <h2>{t("Use your budget in other AI apps")}</h2>
        <p className="help">
          {t("Claude Desktop and other apps that support MCP can read the open budget: months, transactions, reports and forecasts. They can't change anything. Add this to the app's MCP settings (in Claude Desktop: Settings › Developer › Edit Config).")}
        </p>
        <pre className="assistant-mcp">{config}</pre>
        <div>
          <button
            className="secondary"
            onClick={() =>
              void navigator.clipboard
                .writeText(config)
                .then(() => toast({ message: t("Copied.") }))
                .catch(fail)
            }
          >
            <Copy size={14} /> {t("Copy")}
          </button>
        </div>
      </section>
    </>
  );
}
