import {
  Clipboard,
  Image,
  keyboardFrame,
  mount,
  Picker,
  safeAreaInsets,
  Scroll,
  signal,
  Text,
  View,
} from "nsh";
import type { JSX } from "nsh";
import { Input, Menu, MenuItem } from "nsh/base";
import { createNavStack, NavPage, NavStack } from "nsh/base";
import type { NavStackState } from "nsh/base";
import { Ocr } from "scanner-native";
import type { BlockIO, HistoryEntry, ItemView, Preview, SessionView } from "scanner-native";

// --- Fonts & assets ---
import "./assets/fonts/work_sans.ttf";
import "./assets/fonts/plus_jakarta_sans.ttf";
import "./assets/fonts/jetbrains_mono.ttf";
import "./assets/fonts/material_symbols_outlined.ttf";
import appIcon from "./assets/images/app_icon.png";

const F_HEADING = "Work Sans";
const F_MONO = "JetBrains Mono";
const F_ICON = "Material Symbols Outlined";

// --- Routes ---
type Route =
  | { screen: "home" }
  | { screen: "session" }
  | { screen: "adjust" }
  | { screen: "ocr"; item: number }
  | { screen: "note"; item: number | null }
  | { screen: "detail"; id: string };

// --- Shared state ---
const session = signal<SessionView | null>(Ocr.state());
const history = signal<HistoryEntry[]>(Ocr.history());
const preview = signal<Preview | null>(null);
const busy = signal(false);
const toast = signal("");
let nav: NavStackState<Route> | null = null;

function refreshSession(v: SessionView) {
  session.set(v);
}

function refreshHistory() {
  history.set(Ocr.history());
}

function showToast(msg: string) {
  toast.set(msg);
  setTimeout(() => {
    if (toast() === msg) toast.set("");
  }, 2600);
}

function errMsg(e: unknown, fallback: string): string {
  const m = e instanceof Error ? e.message : String(e);
  return m && m !== "cancelled" ? m : fallback;
}

// --- Material icon ---
function Icon(props: { name: string; size?: number; class?: string }) {
  return (
    <Text
      class={props.class || ""}
      style={{ fontFamily: F_ICON, fontSize: props.size ?? 20 }}
    >
      {props.name}
    </Text>
  );
}

// --- Buttons ---
function PrimaryButton(props: { label: string; onPress: () => void; icon?: string; disabled?: boolean; grow?: boolean }) {
  return (
    <View
      role="button"
      onPress={props.disabled ? undefined : props.onPress}
      class={`rounded-(--radius) bg-primary px-4 py-3 items-center justify-center flex-row gap-2 active:bg-secondary ${props.grow ? "flex-1" : "self-stretch"}`}
    >
      {props.icon ? <Icon name={props.icon} size={18} class="text-primary-foreground" /> : null}
      <Text class="text-base font-semibold text-primary-foreground">{props.label}</Text>
    </View>
  );
}

function SecondaryButton(props: { label: string; onPress: () => void; icon?: string; grow?: boolean }) {
  return (
    <View
      role="button"
      onPress={props.onPress}
      class={`rounded-(--radius) bg-card border border-border px-4 py-3 items-center justify-center flex-row gap-2 active:bg-muted ${props.grow ? "flex-1" : "self-stretch"}`}
    >
      {props.icon ? <Icon name={props.icon} size={18} class="text-foreground" /> : null}
      <Text class="text-base font-semibold text-foreground">{props.label}</Text>
    </View>
  );
}

function IconButton(props: { label: string; icon: string; onPress: () => void; danger?: boolean }) {
  return (
    <View
      role="button"
      onPress={props.onPress}
      class="w-9 h-9 rounded-lg border border-border bg-card items-center justify-center active:bg-muted"
    >
      <Icon name={props.icon} size={18} class={props.danger ? "text-destructive" : "text-muted-foreground"} />
    </View>
  );
}

function Chip(props: { label: string; onRemove?: () => void }) {
  return (
    <View class="rounded-sm border border-border bg-muted px-2 py-0.5 flex-row items-center gap-1">
      <Text class="text-xs text-foreground">{props.label}</Text>
      {props.onRemove ? (
        <View role="button" onPress={props.onRemove}>
          <Icon name="close" size={14} class="text-muted-foreground" />
        </View>
      ) : null}
    </View>
  );
}

function Header(props: { title: string; onBack?: () => void; right?: () => JSX.Element; showBrand?: boolean }) {
  const insets = safeAreaInsets();
  return (
    <View
      class="px-4 py-3 border-b border-border bg-background flex-row items-center gap-2"
      style={{ paddingTop: insets().top + 8 }}
    >
      {props.onBack ? (
        <View
          role="button"
          onPress={props.onBack}
          class="w-9 h-9 rounded-lg border border-border bg-card items-center justify-center active:bg-muted"
        >
          <Icon name="arrow_back" size={20} class="text-foreground" />
        </View>
      ) : (
        <View class="flex-row items-center gap-2 flex-1">
          <Image src={appIcon} class="w-7 h-7 rounded-sm border border-border" />
          <Text class="text-xl font-semibold text-foreground" style={{ fontFamily: F_HEADING }}>
            enoki
          </Text>
        </View>
      )}
      {props.onBack ? (
        <Text class="flex-1 text-xl font-semibold text-foreground" style={{ fontFamily: F_HEADING }}>
          {props.title}
        </Text>
      ) : null}
      {props.right ? props.right() : null}
    </View>
  );
}

function Toast() {
  return (
    <View class={`absolute bottom-8 left-0 right-0 items-center ${toast() ? "" : "hidden"}`} style={{ pointerEvents: "none" }}>
      <View class="rounded-(--radius) bg-foreground px-4 py-2">
        <Text class="text-sm text-background">{toast()}</Text>
      </View>
    </View>
  );
}

function CaptureTile(props: { icon: string; label: string; tint: string; onPress: () => void }) {
  return (
    <View
      role="button"
      onPress={props.onPress}
      class="rounded-(--radius) border border-border bg-card py-3 px-2 items-center justify-center gap-1.5 active:bg-muted"
    >
      <Icon name={props.icon} size={22} class={props.tint} />
      <Text class="text-xs text-foreground">{props.label}</Text>
    </View>
  );
}

// --- Home screen ---
function HomeScreen() {
  const query = signal("");
  const bulk = signal(false);
  const selected = signal<Set<string>>(new Set());
  const insets = safeAreaInsets();

  function openCapture(id: string) {
    try {
      refreshSession(Ocr.loadCapture(id));
      nav?.push({ screen: "session" });
    } catch (e) {
      showToast(String(e));
    }
  }

  function openDetail(id: string) {
    nav?.push({ screen: "detail", id });
  }

  function cardTarget(h: HistoryEntry) {
    return () => (h.saved ? openDetail(h.id) : openCapture(h.id));
  }

  async function exportCapture(id: string) {
    busy.set(true);
    try {
      await Ocr.loadCapture(id);
      const name = await Ocr.export();
      showToast(`Exported "${name}"`);
    } catch (e) {
      showToast(errMsg(e, "Could not export"));
    } finally {
      busy.set(false);
    }
  }

  async function removeCapture(id: string) {
    history.set(Ocr.deleteCapture(id));
  }

  function toggleSelect(id: string) {
    const next = new Set(selected());
    if (next.has(id)) next.delete(id);
    else next.add(id);
    selected.set(next);
  }

  const filtered = () => {
    const q = query().trim().toLowerCase();
    if (!q) return history();
    const tokens = q.split(/\s+/);
    return history().filter((h) => {
      const hay = `${h.name} ${h.snippet} ${h.tags.join(" ")} ${h.folder}`.toLowerCase();
      return tokens.every((t) => hay.includes(t));
    });
  };

  function countLabel(): string {
    const n = history().length;
    return `${n} item${n === 1 ? "" : "s"}`;
  }

  function historyCard(h: HistoryEntry) {
    return (
      <View class="rounded-(--radius) border border-border bg-card p-4 gap-3">
        <View role="button" onPress={cardTarget(h)} class="gap-3">
          <View class="flex-row items-start justify-between gap-2">
            <View class="flex-row items-start gap-2 min-w-0 flex-1">
              {bulk() ? (
                <View
                  role="button"
                  onPress={() => toggleSelect(h.id)}
                  class={`w-5 h-5 rounded-sm border mt-0.5 items-center justify-center ${selected().has(h.id) ? "bg-primary border-primary" : "border-border bg-background"}`}
                >
                  {selected().has(h.id) ? <Icon name="check" size={14} class="text-primary-foreground" /> : null}
                </View>
              ) : null}
              <View class="flex-1 min-w-0">
                <Text class="text-base font-semibold text-foreground" style={{ fontFamily: F_HEADING }}>
                  {h.name || "Untitled"}
                </Text>
                <Text class="text-xs text-muted-foreground" style={{ fontFamily: F_MONO }}>
                  {h.itemCount} {h.itemCount === 1 ? "item" : "items"}
                </Text>
              </View>
            </View>
            {h.saved ? (
              <Text class="text-xs text-success" style={{ fontFamily: F_MONO }}>
                Saved
              </Text>
            ) : (
              <View class="rounded-full border border-border bg-background px-2 py-0.5">
                <Text class="text-xs text-warning">Draft</Text>
              </View>
            )}
          </View>

          {h.saved ? (
            <Text class="text-xs text-secondary" style={{ fontFamily: F_MONO }}>
              {h.folder}
            </Text>
          ) : null}
          {h.snippet ? <Text class="text-sm text-muted-foreground line-clamp-2">{h.snippet}</Text> : null}
          {h.tags.length ? (
            <View class="flex-row flex-wrap gap-1">
              {h.tags.map((t) => (
                <Chip  label={`#${t}`} />
              ))}
            </View>
          ) : null}
        </View>

        <View class="pt-2 border-t border-border flex-row items-center justify-between">
          <View role="button" onPress={() => openCapture(h.id)} class="flex-row items-center gap-1.5">
            <Icon name={h.saved ? "add_circle" : "edit"} size={18} class="text-primary" />
            <Text class="text-sm font-semibold text-primary">{h.saved ? "Add Data" : "Edit"}</Text>
          </View>
          <View class="flex-row items-center gap-4">
            <View role="button" onPress={() => removeCapture(h.id)} class="p-1">
              <Icon name="delete_outline" size={20} class="text-muted-foreground" />
            </View>
            <View role="button" onPress={() => exportCapture(h.id)} class="flex-row items-center gap-1.5">
              <Icon name="download" size={18} class="text-foreground" />
              <Text class="text-sm font-semibold text-foreground">Export</Text>
            </View>
          </View>
        </View>
      </View>
    );
  }

  return (
    <NavPage headerVisible={false}>
      <View class="flex-1 bg-background">
        <Header title="enoki" />
        <Scroll class="flex-1" keyboardDismissMode="on-drag">
          <View class="px-4 py-4 gap-6" style={{ paddingBottom: insets().bottom + 24 }}>
            <View class="gap-3">
              <Text class="text-base font-semibold text-foreground" style={{ fontFamily: F_HEADING }}>
                New Capture
              </Text>
              <View class="grid grid-cols-2 md:grid-cols-4 gap-3">
                <CaptureTile icon="document_scanner" label="+ Scan" tint="text-primary" onPress={newScan} />
                <CaptureTile icon="add_photo_alternate" label="+ Image" tint="text-secondary" onPress={importImages} />
                <CaptureTile icon="picture_as_pdf" label="+ PDF" tint="text-secondary" onPress={importPdf} />
                <CaptureTile icon="edit_note" label="+ Note" tint="text-tertiary" onPress={importNote} />
              </View>
            </View>

            <View class="gap-3">
              <View class="flex-row items-center justify-between">
                <View class="flex-row items-baseline gap-2">
                  <Text class="text-base font-semibold text-foreground" style={{ fontFamily: F_HEADING }}>
                    Capture History
                  </Text>
                  <Text class="text-xs text-muted-foreground" style={{ fontFamily: F_MONO }}>
                    {countLabel()}
                  </Text>
                </View>
                <View role="button" onPress={() => bulk.set(!bulk())} class="flex-row items-center gap-1.5 px-2 py-1 rounded-sm border border-border bg-card">
                  <Icon name="checklist" size={16} class="text-foreground" />
                  <Text class="text-xs text-foreground">{bulk() ? "Done" : "Select"}</Text>
                </View>
              </View>

              <View class="rounded-(--radius) border border-border bg-card flex-row items-center gap-2 px-3 py-2">
                <Icon name="search" size={20} class="text-muted-foreground" />
                <Input
                  value={query()}
                  onChange={(e) => query.set(e.value)}
                  placeholder="Search captures, drafts, or #tags..."
                  autoCorrect={false}
                  autoCapitalize="none"
                  class="flex-1 text-foreground"
                />
              </View>

              <View class="gap-3">
                {filtered().length === 0 ? (
                  <Text class="text-sm text-muted-foreground py-6 text-center">No captures yet.</Text>
                ) : (
                  filtered().map((h) => <View >{historyCard(h)}</View>)
                )}
              </View>
            </View>
          </View>
        </Scroll>

        {bulk() ? (
          <View class="border-t border-border bg-background px-4 py-3 flex-row items-center justify-between" style={{ paddingBottom: insets().bottom + 12 }}>
            <View class="flex-row items-center gap-3">
              <Text class="text-sm text-foreground">{selected().size} selected</Text>
              <View role="button" onPress={() => selected.set(new Set(filtered().map((h) => h.id)))}>
                <Text class="text-sm text-primary font-semibold">Select all</Text>
              </View>
            </View>
            <View class="flex-row gap-2">
              <View role="button" onPress={bulkDelete} class="rounded-(--radius) border border-border bg-card px-3 py-2 flex-row items-center gap-1.5">
                <Icon name="delete_outline" size={16} class="text-muted-foreground" />
                <Text class="text-sm text-muted-foreground">Delete</Text>
              </View>
              <View role="button" onPress={bulkExport} class="rounded-(--radius) bg-primary px-3 py-2 flex-row items-center gap-1.5">
                <Icon name="download" size={16} class="text-primary-foreground" />
                <Text class="text-sm text-primary-foreground font-semibold">Export</Text>
              </View>
            </View>
          </View>
        ) : null}
      </View>
      <Toast />
    </NavPage>
  );

  async function newScan() {
    busy.set(true);
    try {
      refreshSession(Ocr.newCapture());
      preview.set(await Ocr.capture());
      nav?.push({ screen: "adjust" });
    } catch (e) {
      showToast(errMsg(e, "Capture failed"));
    } finally {
      busy.set(false);
    }
  }

  async function importImages() {
    busy.set(true);
    try {
      refreshSession(Ocr.newCapture());
      const imgs = await Picker.pickImages({ multiple: true });
      for (const img of imgs) {
        const bytes = await img.file.bytes();
        refreshSession(await Ocr.ocrImage(bytes, img.file.name || "Imported image"));
      }
      refreshHistory();
      nav?.push({ screen: "session" });
    } catch (e) {
      showToast(errMsg(e, "No image picked"));
    } finally {
      busy.set(false);
    }
  }

  async function importPdf() {
    busy.set(true);
    try {
      refreshSession(Ocr.newCapture());
      const files = await Picker.pickFiles({ filters: [{ name: "Documents", extensions: ["pdf"] }] });
      for (const f of files) {
        if (f.file) {
          const bytes = await f.file.bytes();
          refreshSession(Ocr.attachPdf(bytes, f.name));
        }
      }
      refreshHistory();
      nav?.push({ screen: "session" });
    } catch (e) {
      showToast(errMsg(e, "No PDF picked"));
    } finally {
      busy.set(false);
    }
  }

  async function importNote() {
    refreshSession(Ocr.newCapture());
    nav?.push({ screen: "session" });
    nav?.push({ screen: "note", item: null });
  }

  function bulkDelete() {
    for (const id of selected()) history.set(Ocr.deleteCapture(id));
    selected.set(new Set());
  }

  async function bulkExport() {
    if (selected().size === 0) return;
    busy.set(true);
    try {
      const first = selected().values().next().value as string;
      await Ocr.loadCapture(first);
      await Ocr.export();
      showToast(`Exported ${selected().size} capture(s)`);
    } catch (e) {
      showToast(errMsg(e, "Could not export"));
    } finally {
      busy.set(false);
    }
  }
}

// --- Active Capture Session screen ---
function SessionScreen() {
  const tagOpen = signal(false);
  const tagDraft = signal("");
  const insets = safeAreaInsets();

  const s = () => session();
  if (!s()) {
    return (
      <NavPage headerVisible={false}>
        <View class="flex-1 bg-background" />
      </NavPage>
    );
  }

  function addTag() {
    const t = tagDraft().trim();
    if (t) refreshSession(Ocr.addTag(t));
    tagDraft.set("");
    tagOpen.set(false);
  }

  function scanItem(index: number) {
    nav?.push({ screen: "ocr", item: index });
  }

  async function newScan() {
    busy.set(true);
    try {
      preview.set(await Ocr.capture());
      nav?.push({ screen: "adjust" });
    } catch (e) {
      showToast(errMsg(e, "Capture failed"));
    } finally {
      busy.set(false);
    }
  }

  async function importImages() {
    busy.set(true);
    try {
      const imgs = await Picker.pickImages({ multiple: true });
      for (const img of imgs) {
        const bytes = await img.file.bytes();
        refreshSession(await Ocr.ocrImage(bytes, img.file.name || "Imported image"));
      }
    } catch (e) {
      showToast(errMsg(e, "No image picked"));
    } finally {
      busy.set(false);
    }
  }

  async function importPdf() {
    busy.set(true);
    try {
      const files = await Picker.pickFiles({ filters: [{ name: "Documents", extensions: ["pdf"] }] });
      for (const f of files) {
        if (f.file) {
          const bytes = await f.file.bytes();
          refreshSession(Ocr.attachPdf(bytes, f.name));
        }
      }
    } catch (e) {
      showToast(errMsg(e, "No PDF picked"));
    } finally {
      busy.set(false);
    }
  }

  async function back() {
    refreshSession(Ocr.saveDraft());
    refreshHistory();
    nav?.popToRoot();
  }

  async function finishCapture() {
    busy.set(true);
    try {
      refreshSession(await Ocr.finish());
      showToast("Saved");
      refreshHistory();
      nav?.popToRoot();
    } catch (e) {
      if ((e instanceof Error ? e.message : String(e)) !== "cancelled") showToast(errMsg(e, "Could not save"));
    } finally {
      busy.set(false);
    }
  }

  function itemKindIcon(kind: string): string {
    return kind === "scan" ? "document_scanner" : kind === "image" ? "image" : kind === "pdf" ? "picture_as_pdf" : "edit_note";
  }

  function itemCard(item: ItemView, index: number) {
    const hasBlocks = item.kind === "scan" || item.kind === "image";
    return (
      <View class="rounded-(--radius) border border-border bg-card p-3 gap-2.5">
        <View class="flex-row items-center gap-3">
          {item.hasPhoto ? (
            <Image src={item.photoUri} class="w-12 h-14 rounded-sm border border-border" />
          ) : (
            <View class="w-12 h-14 rounded-sm border border-border bg-muted items-center justify-center">
              <Icon name={itemKindIcon(item.kind)} size={20} class="text-primary" />
            </View>
          )}
          <View class="flex-1 min-w-0 gap-0.5">
            <Text class="text-sm font-semibold text-foreground">{item.name}</Text>
            <Text class="text-xs text-muted-foreground">{item.summary}</Text>
          </View>
        </View>
        <View class="pt-2 border-t border-border flex-row items-center justify-between">
          {hasBlocks ? (
            <View role="button" onPress={() => scanItem(index)} class="flex-row items-center gap-1.5">
              <Icon name="edit" size={16} class="text-primary" />
              <Text class="text-sm font-semibold text-primary">Edit Blocks</Text>
            </View>
          ) : item.kind === "note" ? (
            <View role="button" onPress={() => nav?.push({ screen: "note", item: index })} class="flex-row items-center gap-1.5">
              <Icon name="edit" size={16} class="text-primary" />
              <Text class="text-sm font-semibold text-primary">Edit Note</Text>
            </View>
          ) : (
            <View />
          )}
          <View class="flex-row items-center gap-1">
            <IconButton label="up" icon="arrow_upward" onPress={() => refreshSession(Ocr.moveItem(index, -1))} />
            <IconButton label="down" icon="arrow_downward" onPress={() => refreshSession(Ocr.moveItem(index, 1))} />
            <IconButton label="delete" icon="delete_outline" danger onPress={() => refreshSession(Ocr.removeItem(index))} />
          </View>
        </View>
      </View>
    );
  }

  return (
    <NavPage headerVisible={false}>
      <View class="flex-1 bg-background">
        <Header title="Capture" onBack={back} />
        <Scroll class="flex-1" keyboardDismissMode="on-drag">
          <View class="px-4 py-4 gap-5" style={{ paddingBottom: insets().bottom + 24 }}>
            {/* Name */}
            <View class="gap-1">
              <Text class="text-xs text-muted-foreground">Document name</Text>
              <Input
                value={s()!.name}
                onChange={(e) => refreshSession(Ocr.setName(e.value))}
                placeholder="Untitled"
                class="rounded-(--radius) border border-border bg-card px-3 py-2 text-foreground text-lg font-semibold"
              />
            </View>

            {/* Tags */}
            <View class="gap-2">
              <View class="flex-row flex-wrap gap-1.5 items-center">
                {s()!.tags.map((t) => (
                  <Chip label={`#${t}`} onRemove={() => refreshSession(Ocr.removeTag(t))} />
                ))}
                {tagOpen() ? (
                  <View class="flex-row items-center gap-1">
                    <Input
                      value={tagDraft()}
                      onChange={(e) => tagDraft.set(e.value)}
                      onSubmit={addTag}
                      returnKeyType="done"
                      placeholder="tag name"
                      autoFocus
                      autoCorrect={false}
                      autoCapitalize="none"
                      class="text-sm text-foreground rounded-sm border border-border bg-card px-2 py-1"
                    />
                    <View role="button" onPress={addTag} class="px-2 py-1 rounded-sm bg-primary">
                      <Icon name="check" size={16} class="text-primary-foreground" />
                    </View>
                  </View>
                ) : (
                  <View
                    role="button"
                    onPress={() => tagOpen.set(true)}
                    class="flex-row items-center gap-1 px-2 py-1 rounded-sm border border-border bg-card active:bg-muted"
                  >
                    <Icon name="sell" size={14} class="text-muted-foreground" />
                    <Text class="text-xs text-foreground">Add tag</Text>
                  </View>
                )}
              </View>
            </View>

            {/* Add items grid */}
            <View class="grid grid-cols-2 md:grid-cols-4 gap-3">
              <CaptureTile icon="document_scanner" label="+ Scan" tint="text-primary" onPress={newScan} />
              <CaptureTile icon="add_photo_alternate" label="+ Image" tint="text-secondary" onPress={importImages} />
              <CaptureTile icon="picture_as_pdf" label="+ PDF" tint="text-secondary" onPress={importPdf} />
              <CaptureTile icon="edit_note" label="+ Note" tint="text-tertiary" onPress={() => nav?.push({ screen: "note", item: null })} />
            </View>

            {/* Items */}
            <View class="gap-3">
              <Text class="text-base font-semibold text-foreground" style={{ fontFamily: F_HEADING }}>
                Items
              </Text>
              {s()!.items.length === 0 ? (
                <Text class="text-sm text-muted-foreground py-6 text-center">
                  Add a scan, image, PDF, or note to begin.
                </Text>
              ) : (
                s()!.items.map((item, i) => (
                  <View >{itemCard(item, i)}</View>
                ))
              )}
            </View>
          </View>
        </Scroll>

        {/* Sticky Save Capture */}
        <View class="border-t border-border bg-background px-4 py-3" style={{ paddingBottom: insets().bottom + 12 }}>
          <PrimaryButton label="Save Capture" icon="check" onPress={finishCapture} disabled={busy()} />
        </View>
      </View>
      <Toast />
    </NavPage>
  );
}

// --- Scan Image Adjust screen ---
function AdjustScreen() {
  const insets = safeAreaInsets();
  const eraseMode = signal(false);
  const imgSize = signal({ width: 0, height: 0 });

  async function crop() {
    busy.set(true);
    try {
      preview.set(await Ocr.autoCrop());
    } catch (e) {
      showToast(errMsg(e, "Could not crop"));
    } finally {
      busy.set(false);
    }
  }

  let lastEraseRefresh = 0;
  function eraseMove(e: { locationX: number; locationY: number }) {
    const { width, height } = imgSize();
    if (width <= 0 || height <= 0) return;
    Ocr.erase(e.locationX / width, e.locationY / height);
    const now = Date.now();
    if (now - lastEraseRefresh > 80) {
      lastEraseRefresh = now;
      try {
        preview.set(Ocr.refresh());
      } catch (_) {}
    }
  }

  function eraseEnd() {
    try {
      preview.set(Ocr.refresh());
    } catch (_) {}
  }

  async function rotate() {
    busy.set(true);
    try {
      preview.set(await Ocr.rotate());
    } catch (e) {
      showToast(errMsg(e, "Could not rotate"));
    } finally {
      busy.set(false);
    }
  }

  async function retake() {
    busy.set(true);
    try {
      preview.set(await Ocr.capture());
    } catch (e) {
      showToast(errMsg(e, "Capture failed"));
    } finally {
      busy.set(false);
    }
  }

  function discard() {
    Ocr.discard();
    preview.set(null);
    nav?.pop();
  }

  async function sendToOcr() {
    busy.set(true);
    try {
      refreshSession(await Ocr.commit());
      const idx = session()!.items.length - 1;
      nav?.push({ screen: "ocr", item: idx });
    } catch (e) {
      showToast(errMsg(e, "Could not read the page"));
    } finally {
      busy.set(false);
    }
  }

  return (
    <NavPage headerVisible={false}>
      <View class="flex-1 bg-background">
        <Header title="Scan Adjust" onBack={discard} />
        <View class="flex-1 px-4 py-4 gap-3" style={{ paddingBottom: insets().bottom + 16 }}>
          {preview() ? (
            <Image
              src={preview()!.dataUri}
              class="flex-1 rounded-(--radius) border border-border"
              style={{ width: "100%", objectFit: eraseMode() ? "fill" : "contain" }}
              onLayout={(e) => imgSize.set({ width: e.bounds.size.width, height: e.bounds.size.height })}
              onTouchMove={eraseMode() ? eraseMove : undefined}
              onTouchEnd={eraseMode() ? eraseEnd : undefined}
            />
          ) : null}
          {eraseMode() ? (
            <View class="flex-row items-center gap-2 rounded-(--radius) bg-warning/15 px-3 py-2">
              <Icon name="ink_eraser" size={16} class="text-warning" />
              <Text class="text-sm text-warning flex-1">Drag over marks to erase them.</Text>
              <View role="button" onPress={() => eraseMode.set(false)} class="px-2 py-1 rounded-sm bg-primary">
                <Text class="text-xs text-primary-foreground font-semibold">Done</Text>
              </View>
            </View>
          ) : (
            <>
              <View class="flex-row gap-2">
                <SecondaryButton label="Crop" icon="crop" onPress={crop} grow />
                <SecondaryButton label="Rotate" icon="rotate_right" onPress={rotate} grow />
              </View>
              <View class="flex-row gap-2">
                <SecondaryButton label="Retake" icon="photo_camera" onPress={retake} grow />
                <SecondaryButton label="Erase" icon="ink_eraser" onPress={() => eraseMode.set(true)} grow />
              </View>
            </>
          )}
          <PrimaryButton label="Send to OCR" icon="arrow_forward" onPress={sendToOcr} disabled={busy()} />
        </View>
      </View>
      <Toast />
    </NavPage>
  );
}

// --- OCR Review screen ---
type LocalBlock = { id: number; block: BlockIO };

function OcrReviewScreen(props: { item: number }) {
  const itemIndex = props.item;
  const blocks = signal<LocalBlock[]>([]);
  const edits = new Map<number, string>();
  let nextId = 0;
  const mode = signal<"blocks" | "json">("blocks");
  const showScan = signal(true);
  const initialized = signal(false);
  const insets = safeAreaInsets();

  if (!initialized()) {
    initialized.set(true);
    const s = session();
    if (s && itemIndex >= 0 && s.items[itemIndex]) {
      const bs = s.items[itemIndex].blocks;
      blocks.set(bs.map((b, i) => ({ id: i, block: { ...b } })));
      nextId = bs.length;
    }
  }

  function flushEdits() {
    blocks.set(blocks().map((lb) => ({ ...lb, block: { ...lb.block, text: edits.get(lb.id) ?? lb.block.text } })));
    edits.clear();
  }

  function setKind(id: number, kind: string) {
    flushEdits();
    blocks.set(
      blocks().map((lb) =>
        lb.id === id ? { ...lb, block: { ...lb.block, kind, level: kind === "heading" ? Math.max(lb.block.level || 1, 1) : 0 } } : lb,
      ),
    );
  }

  function moveBlock(id: number, dir: number) {
    flushEdits();
    const next = blocks().slice();
    const i = next.findIndex((lb) => lb.id === id);
    const j = i + dir;
    if (i < 0 || j < 0 || j >= next.length) return;
    const tmp = next[i];
    next[i] = next[j];
    next[j] = tmp;
    blocks.set(next);
  }

  function removeBlock(id: number) {
    flushEdits();
    blocks.set(blocks().filter((lb) => lb.id !== id));
  }

  function addBlock() {
    flushEdits();
    blocks.set([...blocks(), { id: nextId++, block: { kind: "paragraph", level: 0, text: "", x0: 0, y0: 0, x1: 0, y1: 0 } }]);
  }

  function addToSession() {
    flushEdits();
    refreshSession(Ocr.setItemBlocks(itemIndex, blocks().map((lb) => lb.block)));
    nav?.pop(2);
    nav?.push({ screen: "session" });
  }

  function blockCard(item: () => LocalBlock, index: () => number) {
    return (
      <View class="rounded-(--radius) border border-border bg-card p-3 gap-2">
        <View class="flex-row items-center justify-between gap-2">
          <View class="flex-row items-center gap-2">
            <Text class="text-xs text-muted-foreground" style={{ fontFamily: F_MONO }}>
              #{index() + 1}
            </Text>
            <KindPicker kind={item().block.kind} onPick={(k) => setKind(item().id, k)} />
          </View>
          <View class="flex-row items-center gap-1">
            <IconButton label="up" icon="arrow_upward" onPress={() => moveBlock(item().id, -1)} />
            <IconButton label="down" icon="arrow_downward" onPress={() => moveBlock(item().id, 1)} />
            <IconButton label="delete" icon="delete_outline" danger onPress={() => removeBlock(item().id)} />
          </View>
        </View>
        <Input
          multiline
          defaultValue={item().block.text}
          onChange={(e) => edits.set(item().id, e.value)}
          placeholder={item().block.kind === "heading" ? "Heading" : "Text"}
          autoCapitalize="sentences"
          autoCorrect={false}
          class={`rounded-sm border border-border bg-background px-2 py-2 text-foreground ${item().block.kind === "heading" ? "font-semibold" : ""}`}
        />
      </View>
    );
  }

  return (
    <NavPage headerVisible={false}>
      <View class="flex-1 bg-background">
        <Header title="OCR Review" onBack={addToSession} />
        <Scroll class="flex-1" keyboardDismissMode="on-drag">
          <View class="px-4 py-4 gap-4" style={{ paddingBottom: insets().bottom + 24 }}>
            {itemIndex >= 0 && session()?.items[itemIndex]?.hasPhoto ? (
              <View class="gap-2">
                <View role="button" onPress={() => showScan.set(!showScan())} class="flex-row items-center gap-1.5">
                  <Icon name="zoom_in" size={16} class="text-primary" />
                  <Text class="text-sm font-semibold text-primary">{showScan() ? "Hide Scan" : "View Scan"}</Text>
                </View>
                {showScan() ? (
                  <Image
                    src={session()!.items[itemIndex].photoUri}
                    class="rounded-(--radius) border border-border"
                    style={{ width: "100%", height: 220, objectFit: "contain" }}
                  />
                ) : null}
              </View>
            ) : null}

            <View class="flex-row rounded-(--radius) border border-border bg-muted p-1 gap-1">
              <ModeButton label="Blocks" active={mode() === "blocks"} onPress={() => mode.set("blocks")} />
              <ModeButton label="JSON" active={mode() === "json"} onPress={() => mode.set("json")} />
            </View>

            {mode() === "blocks" ? (
              <View class="gap-3">
                <Each of={blocks()} key={(lb) => lb.id}>
                  {(item, index) => blockCard(item, index)}
                </Each>
                <View
                  role="button"
                  onPress={addBlock}
                  class="rounded-(--radius) border border-border bg-muted py-2.5 items-center flex-row justify-center gap-1.5 active:bg-card"
                >
                  <Icon name="add_circle" size={18} class="text-primary" />
                  <Text class="text-sm font-semibold text-primary">Add Block</Text>
                </View>
              </View>
            ) : (
              <View class="rounded-(--radius) border border-border bg-card p-3">
                <Text class="text-xs text-foreground" style={{ fontFamily: F_MONO }}>
                  {JSON.stringify(blocks().map((lb) => lb.block), null, 2)}
                </Text>
              </View>
            )}
          </View>
        </Scroll>
        <View class="border-t border-border bg-background px-4 py-3" style={{ paddingBottom: insets().bottom + 12 }}>
          <PrimaryButton label="Save" icon="check" onPress={addToSession} />
        </View>
      </View>
      <Toast />
    </NavPage>
  );
}

function KindPicker(props: { kind: string; onPick: (k: string) => void }) {
  const items = [
    { value: "heading", title: "Heading" },
    { value: "paragraph", title: "Paragraph" },
    { value: "list", title: "List" },
    { value: "code", title: "Code" },
  ];
  const title = items.find((i) => i.value === props.kind)?.title ?? "Paragraph";
  return (
    <Menu
      presentation="popover"
      popupClass="rounded-(--radius) border border-border bg-card py-1 min-w-40"
      trigger={
        <View class="flex-row items-center gap-1 px-2 py-1 rounded-sm border border-border bg-card">
          <Text class="text-xs text-primary font-semibold">{title}</Text>
          <Icon name="arrow_drop_down" size={16} class="text-muted-foreground" />
        </View>
      }
    >
      {items.map((i) => (
        <MenuItem onSelect={() => props.onPick(i.value)} class="px-3 py-2">
          <Text class={`text-sm ${props.kind === i.value ? "text-primary font-semibold" : "text-foreground"}`}>
            {i.title}
          </Text>
        </MenuItem>
      ))}
    </Menu>
  );
}

function ModeButton(props: { label: string; active: boolean; onPress: () => void }) {
  return (
    <View
      role="button"
      onPress={props.onPress}
      class={`flex-1 rounded-sm py-1 items-center ${props.active ? "bg-card" : ""}`}
    >
      <Text class={`text-sm ${props.active ? "text-foreground font-semibold" : "text-muted-foreground"}`}>{props.label}</Text>
    </View>
  );
}

// --- Manual Note Entry screen ---
function NoteScreen(props: { item: number | null }) {
  const insets = safeAreaInsets();
  const title = signal("");
  const content = signal("");
  const initialized = signal(false);

  if (!initialized()) {
    initialized.set(true);
    if (props.item !== null) {
      const s = session();
      if (s && s.items[props.item]) {
        const md = s.items[props.item].markdown || "";
        const m = md.match(/^#\s+(.+)\n+/);
        if (m) {
          title.set(m[1].trim());
          content.set(md.slice(m[0].length));
        } else {
          content.set(md);
        }
      }
    }
  }

  function save() {
    const t = title().trim();
    const c = content().trim();
    let md = t ? `# ${t}\n\n${c}` : c;
    md = md.trim();
    if (md) {
      if (props.item === null) {
        refreshSession(Ocr.addNote(md));
      } else {
        refreshSession(Ocr.setItemMarkdown(props.item, md));
      }
    }
    refreshHistory();
    nav?.pop();
  }

  return (
    <NavPage headerVisible={false}>
      <View class="flex-1 bg-background">
        <Header
          title={props.item === null ? "New Note" : "Edit Note"}
          onBack={save}
          right={() => (
            <Text class="text-xs text-secondary" style={{ fontFamily: F_MONO }}>
              .md
            </Text>
          )}
        />
        <View class="flex-1 px-4 py-3 gap-2">
          <Input
            value={title()}
            onChange={(e) => title.set(e.value)}
            placeholder="Note title"
            autoCapitalize="sentences"
            class="rounded-(--radius) border border-border bg-card px-3 py-2 text-foreground text-lg font-semibold"
          />
          <Input
            multiline
            value={content()}
            onChange={(e) => content.set(e.value)}
            placeholder="Write your note in Markdown…"
            autoCapitalize="sentences"
            class="flex-1 rounded-(--radius) border border-border bg-card px-3 py-2 text-foreground"
          />
        </View>
        <View
          class="border-t border-border bg-background px-4 py-3"
          style={{ paddingBottom: Math.max(insets().bottom, keyboardFrame().height) + 12 }}
        >
          <PrimaryButton label="Save" icon="check" onPress={save} />
        </View>
      </View>
      <Toast />
    </NavPage>
  );
}

// --- Capture Detail screen (read-only) ---
function DetailScreen(props: { id: string }) {
  const tab = signal<"document" | "pages">("document");
  const detail = signal<SessionView | null>(null);
  const insets = safeAreaInsets();

  if (!detail()) {
    try {
      detail.set(Ocr.loadCapture(props.id));
    } catch (e) {
      showToast(String(e));
    }
  }

  const d = () => detail();
  if (!d()) {
    return (
      <NavPage headerVisible={false}>
        <View class="flex-1 bg-background" />
      </NavPage>
    );
  }

  function documentText(): string {
    return d()!.items
      .map((it) =>
        it.kind === "scan" || it.kind === "image"
          ? it.blocks.map((b) => markdownBlockText(b)).join("\n\n")
          : it.markdown,
      )
      .join("\n\n");
  }

  function markdownBlockText(b: BlockIO): string {
    switch (b.kind) {
      case "heading":
        return `${"#".repeat(b.level || 1)} ${b.text}`;
      case "list":
        return b.text.split("\n").map((l) => `- ${l}`).join("\n");
      case "code":
        return `\`\`\`\n${b.text}\n\`\`\``;
      default:
        return b.text;
    }
  }

  function edit() {
    nav?.replace({ screen: "session" });
  }

  async function exportPdf() {
    busy.set(true);
    try {
      const name = await Ocr.export();
      showToast(`Exported "${name}"`);
    } catch (e) {
      showToast(errMsg(e, "Could not export"));
    } finally {
      busy.set(false);
    }
  }

  async function copyAll() {
    await Clipboard.writeText(documentText());
    showToast("Copied");
  }

  function itemKindIcon(kind: string): string {
    return kind === "scan" ? "document_scanner" : kind === "image" ? "image" : kind === "pdf" ? "picture_as_pdf" : "edit_note";
  }

  return (
    <NavPage headerVisible={false}>
      <View class="flex-1 bg-background">
        <Header
          title="Capture Detail"
          onBack={() => nav?.pop()}
          right={() => (
            <View role="button" onPress={copyAll} class="flex-row items-center gap-1 px-2 py-1 rounded-sm border border-border bg-card">
              <Icon name="content_copy" size={16} class="text-foreground" />
              <Text class="text-xs text-foreground">Copy</Text>
            </View>
          )}
        />
        <Scroll class="flex-1">
          <View class="px-4 py-4 gap-5" style={{ paddingBottom: insets().bottom + 24 }}>
            <View class="gap-1.5">
              <Text class="text-xl font-semibold text-foreground" style={{ fontFamily: F_HEADING }}>
                {d()!.name || "Untitled"}
              </Text>
              <Text class="text-xs text-muted-foreground" style={{ fontFamily: F_MONO }}>
                {d()!.items.length} item{d()!.items.length === 1 ? "" : "s"}
              </Text>
              {d()!.folder ? (
                <Text class="text-xs text-secondary" style={{ fontFamily: F_MONO }}>
                  {d()!.folder}
                </Text>
              ) : null}
              {d()!.tags.length ? (
                <View class="flex-row flex-wrap gap-1.5">
                  {d()!.tags.map((t) => (
                    <Chip  label={`#${t}`} />
                  ))}
                </View>
              ) : null}
            </View>

            <View class="flex-row rounded-(--radius) border border-border bg-muted p-1 gap-1">
              <ModeButton label="Document" active={tab() === "document"} onPress={() => tab.set("document")} />
              <ModeButton label={`Pages (${d()!.items.length})`} active={tab() === "pages"} onPress={() => tab.set("pages")} />
            </View>

            {tab() === "document" ? (
              <View class="rounded-(--radius) border border-border bg-card p-4">
                <Text class="text-sm text-foreground select-text">{documentText()}</Text>
              </View>
            ) : (
              <View class="gap-2">
                {d()!.items.map((it, i) => (
                  <View  class="rounded-(--radius) border border-border bg-card p-3 flex-row items-center gap-3">
                    {it.hasPhoto ? (
                      <Image src={it.photoUri} class="w-12 h-14 rounded-sm border border-border" />
                    ) : (
                      <View class="w-12 h-14 rounded-sm border border-border bg-muted items-center justify-center">
                        <Icon name={itemKindIcon(it.kind)} size={20} class="text-primary" />
                      </View>
                    )}
                    <View class="flex-1 gap-0.5">
                      <Text class="text-sm font-semibold text-foreground">{it.name}</Text>
                      <Text class="text-xs text-muted-foreground">{it.summary}</Text>
                    </View>
                    <Icon name="chevron_right" size={18} class="text-muted-foreground" />
                  </View>
                ))}
              </View>
            )}
          </View>
        </Scroll>

        <View class="border-t border-border bg-background px-4 py-3 flex-row gap-2" style={{ paddingBottom: insets().bottom + 12 }}>
          <PrimaryButton label="Edit" icon="edit" onPress={edit} grow />
          <SecondaryButton label="Export" icon="download" onPress={exportPdf} grow />
        </View>
      </View>
      <Toast />
    </NavPage>
  );
}

// --- App shell ---
function App() {
  const stack = createNavStack<Route>([{ screen: "home" }]);
  nav = stack;

  return (
    <NavStack state={stack} style={{ flex: 1 }} onChange={() => refreshHistory()}>
      {(route) => {
        switch (route.screen) {
          case "home":
            return <HomeScreen />;
          case "session":
            return <SessionScreen />;
          case "adjust":
            return <AdjustScreen />;
          case "ocr":
            return <OcrReviewScreen item={route.item} />;
          case "note":
            return <NoteScreen item={route.item} />;
          case "detail":
            return <DetailScreen id={route.id} />;
        }
      }}
    </NavStack>
  );
}

mount(App);
