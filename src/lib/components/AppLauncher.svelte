<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { fade, scale } from "svelte/transition";
  import { cubicOut } from "svelte/easing";

  export type AppEntry = {
    name: string;
    app_id: string;
    category: "app" | "system" | string;
  };

  type FilterMode = "all" | "app" | "system";
  type ViewMode = "apps" | "settings";

  interface IconOption {
    path: string;
    label: string;
    group: "win10" | "win11";
  }

  const ICON_OPTIONS: IconOption[] = [
    { path: "/win10/blue_win10.svg", label: "Blue", group: "win10" },
    { path: "/win10/white_win10.svg", label: "White", group: "win10" },
    { path: "/win10/pride_win10.svg", label: "Pride", group: "win10" },
    { path: "/win11/blue_win11.svg", label: "Blue", group: "win11" },
    { path: "/win11/white_win11.svg", label: "White", group: "win11" },
    { path: "/win11/pride_win11.svg", label: "Pride", group: "win11" },
  ];

  const WIN10_ICONS = ICON_OPTIONS.filter((o) => o.group === "win10");
  const WIN11_ICONS = ICON_OPTIONS.filter((o) => o.group === "win11");

  let {
    open = false,
    currentIcon = "",
    defaultIcon = "/win10/blue_win10.svg",
    onIconChange,
    onClose,
  }: {
    open: boolean;
    currentIcon: string;
    defaultIcon: string;
    onIconChange: (icon: string) => void;
    onClose: (restoreFocus: boolean) => void;
  } = $props();

  let view: ViewMode = $state("apps");
  let apps: AppEntry[] = $state([]);
  let icons: Record<string, string | null> = $state({});
  let loading = $state(false);
  let loadedOnce = $state(false);
  let query = $state("");
  let filter: FilterMode = $state("all");
  let selectedIndex = $state(0);
  let inputEl: HTMLInputElement | undefined = $state();
  let listEl: HTMLDivElement | undefined = $state();
  let iconRequestInFlight = new Set<string>();
  let appsLoadedSession = 0;

  // Settings state
  let draftIcon = $state("");
  let savingIcon = $state(false);
  let saveStatus: "idle" | "saved" | "error" = $state("idle");
  let saveError = $state("");

  let hasUnsavedChanges = $derived(
    draftIcon !== "" && draftIcon !== currentIcon
  );
  let selectedOptionMeta = $derived(
    ICON_OPTIONS.find((o) => o.path === draftIcon) ?? null
  );

  const FILTERS: Array<{ id: FilterMode; label: string }> = [
    { id: "all", label: "All" },
    { id: "app", label: "Apps" },
    { id: "system", label: "System" },
  ];

  function openSettingsView() {
    draftIcon = currentIcon || defaultIcon;
    saveStatus = "idle";
    saveError = "";
    view = "settings";
  }

  function backToApps() {
    view = "apps";
    setTimeout(() => inputEl?.focus(), 10);
  }

  async function saveSelectedIcon() {
    if (!draftIcon || savingIcon) return;
    savingIcon = true;
    saveStatus = "idle";
    saveError = "";
    try {
      const saved = await invoke<string>("save_start_icon", {
        icon: draftIcon,
      });
      onIconChange(saved);
      saveStatus = "saved";
      setTimeout(() => {
        if (saveStatus === "saved") saveStatus = "idle";
      }, 1800);
    } catch (e) {
      saveStatus = "error";
      saveError = String(e);
      console.error("Failed to save start icon:", e);
    } finally {
      savingIcon = false;
    }
  }

  function scoreMatch(name: string, q: string): number {
    if (!q) return 1;
    const lower = name.toLowerCase();
    if (lower === q) return 1000;
    if (lower.startsWith(q)) return 800 - lower.length * 0.1;

    // Word boundary prefix match (e.g. "code" -> "Visual Studio Code")
    const words = lower.split(/[\s\-_.()]+/);
    for (let i = 0; i < words.length; i++) {
      if (words[i].startsWith(q)) {
        return 600 - i * 10 - lower.length * 0.1;
      }
    }

    // Substring match
    const idx = lower.indexOf(q);
    if (idx !== -1) {
      return 400 - idx * 2 - lower.length * 0.1;
    }

    // Fuzzy subsequence match (e.g. "vsc" -> "Visual Studio Code")
    let qi = 0;
    let consecutive = 0;
    let bonus = 0;
    for (let i = 0; i < lower.length && qi < q.length; i++) {
      if (lower[i] === q[qi]) {
        qi++;
        consecutive++;
        bonus += consecutive * 4;
      } else {
        consecutive = 0;
      }
    }
    if (qi === q.length) {
      return 100 + bonus - lower.length * 0.2;
    }
    return -1;
  }

  let filteredApps = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const pool =
      filter === "all" ? apps : apps.filter((a) => a.category === filter);

    if (!q) {
      return pool;
    }

    const scored: Array<{ app: AppEntry; score: number }> = [];
    for (const app of pool) {
      const score = scoreMatch(app.name, q);
      if (score > 0) {
        scored.push({ app, score });
      }
    }
    scored.sort(
      (a, b) =>
        b.score - a.score ||
        a.app.name.toLowerCase().localeCompare(b.app.name.toLowerCase())
    );
    return scored.map((s) => s.app);
  });

  // Split app name into segments to highlight direct substring match
  function getNameParts(
    name: string,
    qRaw: string
  ): Array<{ text: string; match: boolean }> {
    const q = qRaw.trim();
    if (!q) return [{ text: name, match: false }];
    const idx = name.toLowerCase().indexOf(q.toLowerCase());
    if (idx === -1) return [{ text: name, match: false }];
    const parts: Array<{ text: string; match: boolean }> = [];
    if (idx > 0) parts.push({ text: name.slice(0, idx), match: false });
    parts.push({ text: name.slice(idx, idx + q.length), match: true });
    if (idx + q.length < name.length) {
      parts.push({ text: name.slice(idx + q.length), match: false });
    }
    return parts;
  }

  function getMonogram(name: string): string {
    const trimmed = name.trim();
    return trimmed ? trimmed[0].toUpperCase() : "?";
  }

  function getMonogramTone(name: string): string {
    const tones = [
      "bg-sky-500/20 text-sky-300 border-sky-400/25",
      "bg-emerald-500/20 text-emerald-300 border-emerald-400/25",
      "bg-violet-500/20 text-violet-300 border-violet-400/25",
      "bg-amber-500/20 text-amber-300 border-amber-400/25",
      "bg-rose-500/20 text-rose-300 border-rose-400/25",
      "bg-cyan-500/20 text-cyan-300 border-cyan-400/25",
    ];
    let hash = 0;
    for (let i = 0; i < name.length; i++) {
      hash = (hash * 31 + name.charCodeAt(i)) | 0;
    }
    return tones[Math.abs(hash) % tones.length];
  }

  async function fetchIconBatch(ids: string[], session: number) {
    const needed = ids.filter(
      (id) => !(id in icons) && !iconRequestInFlight.has(id)
    );
    if (needed.length === 0) return;

    needed.forEach((id) => iconRequestInFlight.add(id));
    try {
      const batch = await invoke<Record<string, string | null>>(
        "get_app_icons",
        { appIds: needed }
      );
      if (session === appsLoadedSession) {
        icons = { ...icons, ...batch };
      } else {
        icons = { ...batch, ...icons };
      }
    } catch (e) {
      console.error("Failed to fetch app icons", e);
    } finally {
      needed.forEach((id) => iconRequestInFlight.delete(id));
    }
  }

  async function loadAllIconsProgressively(appList: AppEntry[], session: number) {
    const chunkSize = 24;
    for (let i = 0; i < appList.length; i += chunkSize) {
      if (session !== appsLoadedSession) return;
      const chunk = appList.slice(i, i + chunkSize).map((a) => a.app_id);
      await fetchIconBatch(chunk, session);
    }
  }

  async function loadApps() {
    const session = ++appsLoadedSession;
    if (!loadedOnce) loading = true;
    try {
      const list = await invoke<AppEntry[]>("get_installed_apps");
      if (session !== appsLoadedSession) return;
      apps = list;
      loadedOnce = true;
      loading = false;
      loadAllIconsProgressively(list, session);
    } catch (e) {
      console.error("Failed to load installed apps", e);
      loading = false;
    }
  }

  async function launch(app: AppEntry) {
    try {
      await invoke("launch_app", { appId: app.app_id });
      onClose(false);
    } catch (e) {
      console.error(`Failed to launch ${app.name}`, e);
    }
  }

  function scrollSelectedIntoView() {
    if (!listEl) return;
    const item = listEl.querySelector(`[data-app-index="${selectedIndex}"]`);
    if (item instanceof HTMLElement) {
      item.scrollIntoView({ block: "nearest" });
    }
  }

  function handleKeydown(e: KeyboardEvent) {
    if (!open) return;

    if (e.key === "Escape") {
      e.preventDefault();
      if (view === "settings") {
        backToApps();
      } else {
        onClose(true);
      }
      return;
    }

    if (view === "settings") {
      return;
    }

    if (e.key === "ArrowDown") {
      e.preventDefault();
      if (filteredApps.length > 0) {
        selectedIndex = (selectedIndex + 1) % filteredApps.length;
        queueMicrotask(scrollSelectedIntoView);
      }
      return;
    }

    if (e.key === "ArrowUp") {
      e.preventDefault();
      if (filteredApps.length > 0) {
        selectedIndex =
          (selectedIndex - 1 + filteredApps.length) % filteredApps.length;
        queueMicrotask(scrollSelectedIntoView);
      }
      return;
    }

    if (e.key === "Tab") {
      e.preventDefault();
      const idx = FILTERS.findIndex((f) => f.id === filter);
      const next = (idx + (e.shiftKey ? -1 : 1) + FILTERS.length) % FILTERS.length;
      filter = FILTERS[next].id;
      selectedIndex = 0;
      return;
    }

    if (e.key === "Enter") {
      e.preventDefault();
      const target = filteredApps[selectedIndex];
      if (target) {
        launch(target);
      }
    }
  }

  // Keep selected index valid whenever query/filter changes
  $effect(() => {
    void query;
    void filter;
    selectedIndex = 0;
    if (listEl) listEl.scrollTop = 0;
  });

  // Prioritize fetching icons for currently visible search results
  $effect(() => {
    if (!open || view !== "apps") return;
    const topIds = filteredApps.slice(0, 24).map((a) => a.app_id);
    if (topIds.some((id) => !(id in icons))) {
      fetchIconBatch(topIds, appsLoadedSession);
    }
  });

  // Reset & focus when opened
  $effect(() => {
    if (open) {
      view = "apps";
      query = "";
      filter = "all";
      selectedIndex = 0;
      draftIcon = currentIcon || defaultIcon;
      saveStatus = "idle";
      saveError = "";
      loadApps();
      const t1 = setTimeout(() => inputEl?.focus(), 10);
      const t2 = setTimeout(() => inputEl?.focus(), 80);
      return () => {
        clearTimeout(t1);
        clearTimeout(t2);
      };
    }
  });
</script>

<svelte:window onkeydown={handleKeydown} />

{#if open}
  <!-- Backdrop -->
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="fixed inset-0 z-[100] flex items-start justify-center pt-[16vh] bg-black/35 select-none"
    transition:fade={{ duration: 140 }}
    onclick={() => onClose(true)}
  >
    <!-- Spotlight Panel -->
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="w-[92vw] max-w-[600px] rounded-[22px] bg-[#1a1a1a]/94 backdrop-blur-2xl border border-white/10 shadow-[0_28px_90px_rgba(0,0,0,0.78)] ring-1 ring-white/[0.04] overflow-hidden flex flex-col"
      transition:scale={{ start: 0.96, duration: 150, easing: cubicOut }}
      onclick={(e) => e.stopPropagation()}
      role="dialog"
      aria-modal="true"
      aria-label={view === "settings" ? "Launcher Settings" : "App Launcher"}
      tabindex="-1"
    >
      {#if view === "apps"}
        <!-- Search Bar -->
        <div class="flex items-center gap-3 px-4 py-3.5">
          <svg
            class="w-5 h-5 text-white/45 shrink-0"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
            stroke-linecap="round"
            stroke-linejoin="round"
          >
            <circle cx="11" cy="11" r="7" />
            <path d="m20 20-3.5-3.5" />
          </svg>

          <input
            bind:this={inputEl}
            bind:value={query}
            type="text"
            placeholder="Search apps..."
            autocomplete="off"
            spellcheck="false"
            class="w-full bg-transparent text-[16px] text-white placeholder-white/35 outline-none border-none caret-white"
          />

          {#if query}
            <button
              type="button"
              class="w-6 h-6 rounded-full bg-white/10 hover:bg-white/20 text-white/60 hover:text-white flex items-center justify-center transition-colors shrink-0 cursor-pointer"
              onclick={() => {
                query = "";
                inputEl?.focus();
              }}
              aria-label="Clear search"
            >
              <svg
                class="w-3.5 h-3.5"
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                stroke-width="2.2"
                stroke-linecap="round"
              >
                <path d="M18 6 6 18M6 6l12 12" />
              </svg>
            </button>
          {:else}
            <span
              class="text-[10px] font-medium text-white/40 bg-white/[0.06] border border-white/10 rounded-md px-1.5 py-0.5 shrink-0"
            >
              ESC
            </span>
          {/if}
        </div>

        <!-- Filter Chips Row + Settings Button -->
        <div
          class="flex items-center justify-between gap-2 px-4 py-2 border-t border-white/[0.07] bg-white/[0.015]"
        >
          <div class="flex items-center gap-1.5">
            {#each FILTERS as tab (tab.id)}
              <button
                type="button"
                class="px-2.5 py-1 rounded-full text-[11px] font-medium transition-all cursor-pointer border {filter ===
                tab.id
                  ? 'bg-white/15 text-white border-white/15'
                  : 'bg-transparent text-white/50 border-transparent hover:text-white/80 hover:bg-white/[0.06]'}"
                onclick={() => {
                  filter = tab.id;
                  inputEl?.focus();
                }}
              >
                {tab.label}
              </button>
            {/each}
          </div>

          <div class="flex items-center gap-2.5">
            <span class="text-[11px] text-white/35">
              {filteredApps.length}
              {filteredApps.length === 1 ? "app" : "apps"}
            </span>
            <button
              type="button"
              class="flex items-center gap-1.5 px-2.5 py-1 rounded-full text-[11px] font-medium text-white/60 hover:text-white bg-white/[0.04] hover:bg-white/[0.1] border border-white/10 transition-colors cursor-pointer"
              onclick={openSettingsView}
              aria-label="Launcher Settings"
            >
              <svg
                class="w-3.5 h-3.5"
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                stroke-width="2"
                stroke-linecap="round"
                stroke-linejoin="round"
              >
                <circle cx="12" cy="12" r="3" />
                <path
                  d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.26.604.852.997 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"
                />
              </svg>
              <span>Settings</span>
            </button>
          </div>
        </div>

        <!-- Results List -->
        <div
          bind:this={listEl}
          class="launcher-scroll max-h-[372px] overflow-y-auto px-2 py-2 border-t border-white/[0.07] flex flex-col gap-0.5"
        >
          {#if loading && apps.length === 0}
            <div class="py-12 flex flex-col items-center justify-center gap-2">
              <div
                class="w-5 h-5 rounded-full border-2 border-white/15 border-t-white/70 animate-spin"
              ></div>
              <span class="text-[12px] text-white/45">Loading apps...</span>
            </div>
          {:else if filteredApps.length === 0}
            <div class="py-12 flex flex-col items-center justify-center gap-1">
              <span class="text-[13px] text-white/60 font-medium">
                No apps found
              </span>
              <span class="text-[11px] text-white/35">
                Nothing matching "{query.trim()}"
              </span>
            </div>
          {:else}
            {#each filteredApps as app, i (app.app_id)}
              {@const isSelected = i === selectedIndex}
              <button
                type="button"
                data-app-index={i}
                class="w-full flex items-center gap-3 px-2.5 py-2 rounded-xl text-left transition-colors cursor-pointer {isSelected
                  ? 'bg-white/[0.11] text-white'
                  : 'text-white/85 hover:bg-white/[0.05]'}"
                onmouseenter={() => (selectedIndex = i)}
                onclick={() => launch(app)}
              >
                <!-- App Icon -->
                {#if icons[app.app_id]}
                  <img
                    src={icons[app.app_id]!}
                    alt=""
                    class="w-8 h-8 rounded-lg object-contain shrink-0"
                    draggable="false"
                  />
                {:else}
                  <div
                    class="w-8 h-8 rounded-lg border flex items-center justify-center text-[13px] font-semibold shrink-0 {getMonogramTone(
                      app.name
                    )}"
                  >
                    {getMonogram(app.name)}
                  </div>
                {/if}

                <!-- Name & Category -->
                <div class="flex flex-col min-w-0 flex-1">
                  <span class="text-[13px] font-medium leading-snug truncate">
                    {#each getNameParts(app.name, query) as part}
                      {#if part.match}
                        <span
                          class="text-white bg-white/15 rounded-[3px] px-[1px]"
                        >
                          {part.text}
                        </span>
                      {:else}
                        {part.text}
                      {/if}
                    {/each}
                  </span>
                  <span
                    class="text-[11px] text-white/40 leading-tight truncate"
                  >
                    {app.category === "system" ? "System" : "Application"}
                  </span>
                </div>

                <!-- Enter Hint Badge -->
                {#if isSelected}
                  <span
                    class="w-6 h-5 rounded-md bg-white/[0.09] border border-white/10 text-white/60 text-[11px] flex items-center justify-center shrink-0"
                  >
                    ↵
                  </span>
                {/if}
              </button>
            {/each}
          {/if}
        </div>

        <!-- Subtle Footer Hints -->
        <div
          class="flex items-center justify-between px-4 py-2 border-t border-white/[0.06] bg-white/[0.015] text-[10px] text-white/35"
        >
          <div class="flex items-center gap-3">
            <span>↑↓ navigate</span>
            <span>↵ launch</span>
            <span>tab filter</span>
          </div>
          <span>esc close</span>
        </div>
      {:else}
        <!-- Settings Header -->
        <div
          class="flex items-center justify-between px-4 py-3 border-b border-white/[0.07]"
        >
          <div class="flex items-center gap-2.5">
            <button
              type="button"
              class="w-7 h-7 rounded-lg bg-white/[0.05] hover:bg-white/[0.12] border border-white/10 text-white/75 hover:text-white flex items-center justify-center transition-colors cursor-pointer"
              onclick={backToApps}
              aria-label="Back to apps"
            >
              <svg
                class="w-4 h-4"
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                stroke-width="2"
                stroke-linecap="round"
                stroke-linejoin="round"
              >
                <path d="m15 18-6-6 6-6" />
              </svg>
            </button>
            <div class="flex flex-col">
              <span class="text-[14px] font-semibold text-white leading-tight">
                Start Menu Icon
              </span>
              <span class="text-[11px] text-white/40">
                Choose the icon shown in the sidebar
              </span>
            </div>
          </div>

          <span
            class="text-[10px] font-medium text-white/40 bg-white/[0.06] border border-white/10 rounded-md px-1.5 py-0.5 shrink-0"
          >
            ESC
          </span>
        </div>

        <!-- Settings Body -->
        <div class="px-4 py-4 flex flex-col gap-4">
          <!-- Live Preview Card -->
          <div
            class="flex items-center justify-between gap-4 rounded-2xl bg-white/[0.03] border border-white/[0.08] p-3.5"
          >
            <div class="flex items-center gap-3.5">
              <div
                class="w-14 h-14 rounded-xl bg-[#111111] border border-white/10 flex items-center justify-center shrink-0"
              >
                {#if draftIcon}
                  <img
                    src={draftIcon}
                    alt="Selected icon preview"
                    class="w-9 h-9 object-contain"
                    draggable="false"
                  />
                {/if}
              </div>
              <div class="flex flex-col gap-0.5">
                <span class="text-[10px] uppercase tracking-wider text-white/40">
                  Preview
                </span>
                <span class="text-[13px] font-medium text-white">
                  {#if selectedOptionMeta}
                    {selectedOptionMeta.group === "win10"
                      ? "Windows 10"
                      : "Windows 11"} · {selectedOptionMeta.label}
                  {:else}
                    Custom
                  {/if}
                </span>
                <span class="text-[11px] text-white/45">
                  {#if draftIcon === currentIcon}
                    Currently saved
                  {:else}
                    Unsaved change — click Save to apply
                  {/if}
                </span>
              </div>
            </div>

            <!-- Mini Cosmic Sidebar Corner Preview -->
            <div
              class="w-24 h-16 rounded-xl border border-white/10 overflow-hidden flex flex-col bg-[#141414] shrink-0"
              title="Sidebar preview"
            >
              <div class="h-2 w-full bg-[#1e1e1e] shrink-0"></div>
              <div class="flex flex-1 min-h-0">
                <div
                  class="w-9 h-full bg-[#1e1e1e] flex items-start justify-center pt-1.5"
                >
                  {#if draftIcon}
                    <img
                      src={draftIcon}
                      alt=""
                      class="w-5 h-5 object-contain"
                      draggable="false"
                    />
                  {/if}
                </div>
                <div class="relative flex-1 bg-gradient-to-br from-sky-900/40 to-indigo-950/60">
                  <div
                    class="absolute top-0 left-0 w-3 h-3 pointer-events-none"
                    style="background: radial-gradient(circle at 100% 100%, transparent 11px, #1e1e1e 12px);"
                  ></div>
                </div>
              </div>
            </div>
          </div>

          <!-- Windows 10 Icons -->
          <div class="flex flex-col gap-2">
            <span class="text-[11px] font-medium text-white/50 px-0.5">
              Windows 10
            </span>
            <div class="grid grid-cols-3 gap-2.5">
              {#each WIN10_ICONS as opt (opt.path)}
                {@const isDraft = draftIcon === opt.path}
                {@const isSaved = currentIcon === opt.path}
                <button
                  type="button"
                  class="relative flex flex-col items-center gap-2 py-3 px-2 rounded-xl border transition-all cursor-pointer {isDraft
                    ? 'bg-white/[0.11] border-sky-400/70 shadow-[0_0_0_1px_rgba(56,189,248,0.2)]'
                    : 'bg-white/[0.03] border-white/[0.08] hover:bg-white/[0.07] hover:border-white/20'}"
                  onclick={() => {
                    draftIcon = opt.path;
                    saveStatus = "idle";
                  }}
                >
                  {#if isSaved}
                    <span
                      class="absolute top-1.5 right-1.5 w-1.5 h-1.5 rounded-full bg-emerald-400"
                      title="Currently saved"
                    ></span>
                  {/if}
                  <img
                    src={opt.path}
                    alt="Windows 10 {opt.label}"
                    class="w-7 h-7 object-contain"
                    draggable="false"
                  />
                  <span
                    class="text-[11px] font-medium {isDraft
                      ? 'text-white'
                      : 'text-white/65'}"
                  >
                    {opt.label}
                  </span>
                </button>
              {/each}
            </div>
          </div>

          <!-- Windows 11 Icons -->
          <div class="flex flex-col gap-2">
            <span class="text-[11px] font-medium text-white/50 px-0.5">
              Windows 11
            </span>
            <div class="grid grid-cols-3 gap-2.5">
              {#each WIN11_ICONS as opt (opt.path)}
                {@const isDraft = draftIcon === opt.path}
                {@const isSaved = currentIcon === opt.path}
                <button
                  type="button"
                  class="relative flex flex-col items-center gap-2 py-3 px-2 rounded-xl border transition-all cursor-pointer {isDraft
                    ? 'bg-white/[0.11] border-sky-400/70 shadow-[0_0_0_1px_rgba(56,189,248,0.2)]'
                    : 'bg-white/[0.03] border-white/[0.08] hover:bg-white/[0.07] hover:border-white/20'}"
                  onclick={() => {
                    draftIcon = opt.path;
                    saveStatus = "idle";
                  }}
                >
                  {#if isSaved}
                    <span
                      class="absolute top-1.5 right-1.5 w-1.5 h-1.5 rounded-full bg-emerald-400"
                      title="Currently saved"
                    ></span>
                  {/if}
                  <img
                    src={opt.path}
                    alt="Windows 11 {opt.label}"
                    class="w-7 h-7 object-contain"
                    draggable="false"
                  />
                  <span
                    class="text-[11px] font-medium {isDraft
                      ? 'text-white'
                      : 'text-white/65'}"
                  >
                    {opt.label}
                  </span>
                </button>
              {/each}
            </div>
          </div>

          {#if saveError}
            <p class="text-[11px] text-red-400">{saveError}</p>
          {/if}
        </div>

        <!-- Settings Footer Actions -->
        <div
          class="flex items-center justify-between px-4 py-3 border-t border-white/[0.07] bg-white/[0.015]"
        >
          <button
            type="button"
            class="text-[11px] font-medium text-white/50 hover:text-white/85 transition-colors cursor-pointer disabled:opacity-35 disabled:cursor-default"
            disabled={draftIcon === defaultIcon}
            onclick={() => {
              draftIcon = defaultIcon;
              saveStatus = "idle";
            }}
          >
            Reset to Default
          </button>

          <div class="flex items-center gap-2">
            {#if saveStatus === "saved"}
              <span class="text-[11px] text-emerald-400 font-medium">
                Saved
              </span>
            {/if}
            <button
              type="button"
              class="px-3 py-1.5 rounded-lg text-[12px] font-medium text-white/70 hover:text-white bg-white/[0.05] hover:bg-white/[0.1] border border-white/10 transition-colors cursor-pointer"
              onclick={backToApps}
            >
              Back
            </button>
            <button
              type="button"
              class="px-3.5 py-1.5 rounded-lg text-[12px] font-medium transition-colors cursor-pointer disabled:opacity-40 disabled:cursor-default {hasUnsavedChanges
                ? 'bg-sky-500 hover:bg-sky-400 text-white'
                : 'bg-white/10 text-white/60'}"
              disabled={!hasUnsavedChanges || savingIcon}
              onclick={saveSelectedIcon}
            >
              {savingIcon ? "Saving..." : "Save"}
            </button>
          </div>
        </div>
      {/if}
    </div>
  </div>
{/if}

<style>
  .launcher-scroll::-webkit-scrollbar {
    width: 6px;
  }

  .launcher-scroll::-webkit-scrollbar-track {
    background: transparent;
  }

  .launcher-scroll::-webkit-scrollbar-thumb {
    background: rgba(255, 255, 255, 0.14);
    border-radius: 9999px;
  }

  .launcher-scroll::-webkit-scrollbar-thumb:hover {
    background: rgba(255, 255, 255, 0.24);
  }
</style>
