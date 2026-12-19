<script lang="ts">
  import "./layout.css";
  import type { LayoutProps } from "./$types";

  let { children }: LayoutProps = $props();
</script>

{@render children()}

<style>
  :global(body) {
    font-family: "JetBrains Mono", monospace;
  }
</style>
