<script lang="ts">
  // The one pattern for destructive actions: the first press arms the button and says what will
  // happen, the second does it. It disarms after six seconds, on a click anywhere else, or on
  // Escape. Not on blur: a press through the accessibility API need not leave focus on the
  // button, and focus moving should not cancel what the person just chose.
  let {
    label,
    confirm,
    onconfirm,
    size = "small",
    disabled = false,
  }: {
    label: string;
    /** Armed wording naming the object, e.g. "Delete this screenshot". */
    confirm: string;
    onconfirm: () => void;
    size?: "small" | "secondary";
    disabled?: boolean;
  } = $props();

  let armed = $state(false);
  let el = $state<HTMLButtonElement | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;

  function disarm() {
    armed = false;
    clearTimeout(timer);
  }

  function click() {
    if (!armed) {
      armed = true;
      clearTimeout(timer);
      timer = setTimeout(disarm, 6000);
      return;
    }
    disarm();
    onconfirm();
  }

  function outside(e: PointerEvent) {
    if (armed && el && !el.contains(e.target as Node)) disarm();
  }

  function key(e: KeyboardEvent) {
    if (armed && e.key === "Escape") disarm();
  }
</script>

<svelte:window onpointerdown={outside} onkeydown={key} />

<button bind:this={el} class="{size} danger" class:armed {disabled} onclick={click} aria-live="polite">
  {armed ? confirm : label}
</button>
