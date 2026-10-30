<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "./api";
  import { nav } from "./nav.svelte";

  // Shown wherever recordings are read or made: the drive holding them can be unplugged or
  // renamed while Handoff is open, and screenshots then fail to load.
  let missing = $state<string | null>(null);

  async function check() {
    try {
      missing = (await api.storageLocation()).unavailable;
    } catch {
      missing = null;
    }
  }

  onMount(check);
</script>

<svelte:window onfocus={check} />

{#if missing}
  <div class="panel warn" role="alert">
    <p>
      Recordings are kept in <code>{missing}</code>, which is not connected, so screenshots cannot
      be shown and recording is off. Connect the drive and reopen Handoff, or choose another
      location in <button class="link" onclick={() => (nav.tab = "settings")}>Settings</button>.
    </p>
  </div>
{/if}
