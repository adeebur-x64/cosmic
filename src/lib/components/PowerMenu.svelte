<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { fade, scale } from "svelte/transition";
  import { cubicOut } from "svelte/easing";

  type PowerActionId = "shutdown" | "restart" | "sleep" | "hibernate" | "quit";

  interface PowerOption {
    id: PowerActionId;
    label: string;
    activeBorder: string;
    activeIcon: string;
    activeLabel: string;
    activeArrow: string;
    idleIcon: string;
  }

  const OPTIONS: PowerOption[] = [
    {
      id: "shutdown",
      label: "shutdown",
      activeBorder: "border-red-500 shadow-[0_0_24px_rgba(239,68,68,0.28)]",
      activeIcon: "text-red-400",
      activeLabel: "text-red-300",
      activeArrow: "border-red-500/80 text-red-400 hover:bg-red-500/15",
      idleIcon: "text-white/75",
    },
    {
      id: "restart",
      label: "restart",
      activeBorder:
        "border-emerald-500 shadow-[0_0_24px_rgba(16,185,129,0.28)]",
      activeIcon: "text-emerald-400",
      activeLabel: "text-emerald-300",
      activeArrow:
        "border-emerald-500/80 text-emerald-400 hover:bg-emerald-500/15",
      idleIcon: "text-white/75",
    },
    {
      id: "sleep",
      label: "sleep",
      activeBorder: "border-yellow-400 shadow-[0_0_24px_rgba(250,204,21,0.26)]",
      activeIcon: "text-yellow-300",
      activeLabel: "text-yellow-200",
      activeArrow:
        "border-yellow-400/80 text-yellow-300 hover:bg-yellow-400/15",
      idleIcon: "text-white/75",
    },
    {
      id: "hibernate",
      label: "hibernate",
      activeBorder: "border-blue-500 shadow-[0_0_24px_rgba(59,130,246,0.28)]",
      activeIcon: "text-blue-400",
      activeLabel: "text-blue-300",
      activeArrow: "border-blue-500/80 text-blue-400 hover:bg-blue-500/15",
      idleIcon: "text-white/75",
    },
    {
      id: "quit",
      label: "quit cosmic",
      activeBorder:
        "border-purple-400 shadow-[0_0_24px_rgba(192,132,252,0.28)]",
      activeIcon: "text-purple-300",
      activeLabel: "text-purple-200",
      activeArrow:
        "border-purple-400/80 text-purple-300 hover:bg-purple-400/15",
      idleIcon: "text-white/75",
    },
  ];

  let {
    open = false,
    onClose,
  }: {
    open: boolean;
    onClose: (restoreFocus: boolean) => void;
  } = $props();

  let selectedIndex = $state(0);
  let errorMessage: string | null = $state(null);
  let dialogEl: HTMLDivElement | undefined = $state();

  async function executeAction(action: PowerActionId) {
    errorMessage = null;
    try {
      onClose(false);
      await invoke("run_power_action", { action });
    } catch (e) {
      errorMessage = String(e);
      console.error(`Failed to run power action "${action}":`, e);
    }
  }

  function handleKeydown(e: KeyboardEvent) {
    if (!open) return;

    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      onClose(true);
      return;
    }

    if (e.key === "ArrowRight" || (e.key === "Tab" && !e.shiftKey)) {
      e.preventDefault();
      e.stopPropagation();
      selectedIndex = (selectedIndex + 1) % OPTIONS.length;
      return;
    }

    if (e.key === "ArrowLeft" || (e.key === "Tab" && e.shiftKey)) {
      e.preventDefault();
      e.stopPropagation();
      selectedIndex = (selectedIndex - 1 + OPTIONS.length) % OPTIONS.length;
      return;
    }

    if (e.key === "Enter" || e.key === " ") {
      if (e.repeat) return;
      e.preventDefault();
      e.stopPropagation();
      const target = OPTIONS[selectedIndex];
      if (target) {
        executeAction(target.id);
      }
    }
  }

  $effect(() => {
    if (open) {
      selectedIndex = 0;
      errorMessage = null;
      const t1 = setTimeout(() => dialogEl?.focus(), 10);
      const t2 = setTimeout(() => dialogEl?.focus(), 80);
      return () => {
        clearTimeout(t1);
        clearTimeout(t2);
      };
    }
  });
</script>

<svelte:window onkeydowncapture={handleKeydown} />

{#if open}
  <!-- Dim Translucent Black Backdrop (preserves view of desktop behind) -->
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    bind:this={dialogEl}
    class="fixed inset-0 z-[110] flex flex-col items-center justify-center bg-black/62 backdrop-blur-md select-none outline-none"
    transition:fade={{ duration: 160 }}
    onclick={() => onClose(true)}
    role="dialog"
    aria-modal="true"
    aria-label="Power Options"
    tabindex="-1"
  >
    <!-- Picker Row -->
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="flex items-start justify-center gap-8 sm:gap-10"
      transition:scale={{ start: 0.94, duration: 180, easing: cubicOut }}
      onclick={(e) => e.stopPropagation()}
    >
      {#each OPTIONS as opt, i (opt.id)}
        {@const isSelected = i === selectedIndex}
        <div class="flex flex-col items-center gap-3">
          <button
            type="button"
            class="group flex flex-col items-center gap-3 cursor-pointer outline-none bg-transparent"
            onmouseenter={() => (selectedIndex = i)}
            onclick={() => executeAction(opt.id)}
          >
            <!-- Circular Icon with Colored Border on Hover / Selection -->
            <div
              class="w-[88px] h-[88px] rounded-full border-2 flex items-center justify-center transition-all duration-150 {isSelected
                ? `${opt.activeBorder} ${opt.activeIcon} scale-[1.04]`
                : `border-transparent ${opt.idleIcon}`}"
            >
              {#if opt.id === "shutdown"}
                <svg
                  class="w-10 h-10"
                  viewBox="0 0 24 24"
                  fill="none"
                  stroke="currentColor"
                  stroke-width="1.9"
                  stroke-linecap="round"
                >
                  <path d="M12 3v8" />
                  <path d="M6.3 6.3a8 8 0 1 0 11.4 0" />
                </svg>
              {:else if opt.id === "restart"}
                <svg
                  class="w-10 h-10"
                  viewBox="0 0 24 24"
                  fill="none"
                  stroke="currentColor"
                  stroke-width="1.9"
                  stroke-linecap="round"
                  stroke-linejoin="round"
                >
                  <path d="M21 12a9 9 0 1 1-2.64-6.36" />
                  <path d="M21 3v6h-6" />
                </svg>
              {:else if opt.id === "sleep"}
                <svg
                  class="w-9 h-9"
                  viewBox="0 0 24 24"
                  fill="none"
                  stroke="currentColor"
                  stroke-width="1.9"
                  stroke-linecap="round"
                  stroke-linejoin="round"
                >
                  <path d="M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8z" />
                </svg>
              {:else if opt.id === "hibernate"}
                <svg
                  class="w-10 h-10"
                  viewBox="0 0 24 24"
                  fill="none"
                  stroke="currentColor"
                  stroke-width="1.8"
                  stroke-linecap="round"
                  stroke-linejoin="round"
                >
                  <line x1="12" y1="2" x2="12" y2="22" />
                  <line x1="2" y1="12" x2="22" y2="12" />
                  <path d="m20 16-4-4 4-4" />
                  <path d="m4 8 4 4-4 4" />
                  <path d="m16 4-4 4-4-4" />
                  <path d="m8 20 4-4 4 4" />
                </svg>
              {:else}
                <svg
                  class="w-9 h-9"
                  viewBox="0 0 24 24"
                  fill="none"
                  stroke="currentColor"
                  stroke-width="1.9"
                  stroke-linecap="round"
                  stroke-linejoin="round"
                >
                  <path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4" />
                  <polyline points="16 17 21 12 16 7" />
                  <line x1="21" y1="12" x2="9" y2="12" />
                </svg>
              {/if}
            </div>

            <!-- Label -->
            <span
              class="text-[12px] font-medium tracking-tight transition-colors {isSelected
                ? opt.activeLabel
                : 'text-white/60'}"
            >
              {opt.label}
            </span>
          </button>

          <!-- Up-Arrow Confirm Button Under Active Option -->
          <div class="h-8 flex items-center justify-center">
            {#if isSelected}
              <button
                type="button"
                class="w-7 h-7 rounded-full border flex items-center justify-center transition-all cursor-pointer {opt.activeArrow}"
                onclick={() => executeAction(opt.id)}
                aria-label="Confirm {opt.label}"
                transition:fade={{ duration: 110 }}
              >
                <svg
                  class="w-3.5 h-3.5"
                  viewBox="0 0 24 24"
                  fill="none"
                  stroke="currentColor"
                  stroke-width="2.2"
                  stroke-linecap="round"
                  stroke-linejoin="round"
                >
                  <path d="M12 19V5" />
                  <path d="m6 11 6-6 6 6" />
                </svg>
              </button>
            {/if}
          </div>
        </div>
      {/each}
    </div>

    {#if errorMessage}
      <p class="mt-4 text-[12px] text-red-400">{errorMessage}</p>
    {/if}

    <!-- Bottom Subtle Cancel Button & Shortcut Hints -->
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="absolute bottom-10 flex flex-col items-center gap-3"
      onclick={(e) => e.stopPropagation()}
    >
      <button
        type="button"
        class="w-8 h-8 rounded-full border border-white/55 text-white/80 hover:text-white hover:border-white hover:bg-white/15 flex items-center justify-center transition-all cursor-pointer"
        onclick={() => onClose(true)}
        aria-label="Cancel"
        title="Cancel (Esc)"
      >
        <svg
          class="w-4 h-4"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="2.1"
          stroke-linecap="round"
        >
          <path d="M18 6 6 18M6 6l12 12" />
        </svg>
      </button>
      <span class="text-[10px] text-white/40 tracking-wide">
        ←→ select · ↵ confirm · esc cancel
      </span>
    </div>
  </div>
{/if}
