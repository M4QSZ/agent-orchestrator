// Pointer/keyboard scrubbing and smooth hover preview card for Antes & Después rails.

const SVG_H = 260;
const PITCH = { before: 14, after: 10 };

export function createRailController({ $, state, sendInput }) {
  function showCard(side, slotIdx) {
    const card = $(`card-${side}`);
    const t = state.turns[slotIdx];
    if (!t) return;
    const count = state.turns.length;
    const pitch = PITCH[side] || 10;
    const fullH = count * pitch;
    const rail = $(`rail-${side}`);
    const svgRect = $(`svg-${side}`).getBoundingClientRect();
    const frameRect = rail.parentElement.getBoundingClientRect();
    const barY = (svgRect.top - frameRect.top) + (SVG_H - fullH) * 0.5 + (slotIdx + 0.5) * pitch;
    const top = Math.max(12, Math.min(frameRect.height - 122, barY - 46));
    card.style.setProperty("--card-y", `${Math.round(top)}px`);

    const playing = state.latest?.playing_voice_slot === slotIdx;
    if (state.cardSlot[side] !== slotIdx || state.cardPlaying[side] !== playing) {
      state.cardSlot[side] = slotIdx;
      state.cardPlaying[side] = playing;
      const tag = t.voice_note_file
        ? `Nota de voz · ${t.voice_duration}`
        : (t.files_modified ? `${t.files_modified} arch.` : t.kind);
      card.innerHTML = `
        <div class="hover-card-meta"><span>Intercambio ${slotIdx + 1} de ${count}</span><span>${tag}</span></div>
        <div class="hover-card-title">${t.title}</div>
        <div class="hover-card-snippet">${t.user_prompt}</div>
        ${t.voice_note_file ? `<button type="button" class="hover-card-play">${playing ? "Detener nota de voz" : "Reproducir nota de voz"}</button>` : ""}`;
      const playBtn = card.querySelector(".hover-card-play");
      if (playBtn) {
        playBtn.onclick = () => sendInput({ playing_voice_slot: playing ? null : slotIdx, active_slot: slotIdx }, true);
      }
    }
    card.classList.add("open");
    card.setAttribute("aria-hidden", "false");
  }

  function hideCard(side) {
    const card = $(`card-${side}`);
    card.classList.remove("open");
    card.setAttribute("aria-hidden", "true");
  }

  function hideCards() {
    hideCard("before");
    hideCard("after");
  }

  function clearHoverNow() {
    clearTimeout(state.closeTimer);
    sendInput({ before_hovered: false, before_cursor: null, after_hovered: false, after_cursor: null }, true);
    hideCards();
  }

  window.addEventListener("blur", clearHoverNow);
  document.addEventListener("pointerleave", clearHoverNow);

  // Stable fixed-grid mapping matches each rail's exact vertical pitch 1:1.
  function cursorFromPointer(side, clientY) {
    const count = state.turns.length;
    if (count === 0) return 0;
    const pitch = PITCH[side] || 10;
    const r = $(`svg-${side}`).getBoundingClientRect();
    const fullH = count * pitch;
    const localY = ((clientY - r.top) / r.height) * SVG_H - (SVG_H - fullH) * 0.5;
    return Math.max(0, Math.min(count - 1, localY / pitch - 0.5));
  }

  function wireRail(side) {
    const rail = $(`rail-${side}`);
    const card = $(`card-${side}`);
    const other = side === "before" ? "after" : "before";
    const pushHover = (cur, immediate = false) => {
      clearTimeout(state.closeTimer);
      const synced = $("sync-hover-chk").checked;
      const patch = side === "before"
        ? { before_hovered: true, before_cursor: cur, ...(synced ? {} : { after_hovered: false, after_cursor: null }) }
        : { after_hovered: true, after_cursor: cur, ...(synced ? {} : { before_hovered: false, before_cursor: null }) };
      sendInput(patch, immediate);
      const idx = Math.round(cur);
      showCard(side, idx);
      if (synced) showCard(other, idx);
      else hideCard(other);
    };
    const scheduleLeave = (ev, delayMs = 110) => {
      clearTimeout(state.closeTimer);
      const related = ev?.relatedTarget;
      if (related && (rail.contains(related) || card.contains(related))) return;
      if (ev && ev.currentTarget === rail) {
        const rr = rail.getBoundingClientRect();
        const cr = card.getBoundingClientRect();
        const towardCard = card.classList.contains("open")
          && ev.clientX >= rr.right - 2
          && ev.clientY >= cr.top - 16
          && ev.clientY <= cr.bottom + 16;
        if (!towardCard) {
          clearHoverNow();
          return;
        }
      }
      if (delayMs <= 0) { clearHoverNow(); return; }
      state.closeTimer = setTimeout(clearHoverNow, delayMs);
    };

    rail.addEventListener("pointerenter", (ev) => pushHover(cursorFromPointer(side, ev.clientY), true));
    rail.addEventListener("pointermove", (ev) => pushHover(cursorFromPointer(side, ev.clientY), false));
    rail.addEventListener("pointerleave", (ev) => scheduleLeave(ev, 110));
    rail.addEventListener("blur", (ev) => scheduleLeave(ev, 0));
    card.addEventListener("pointerenter", () => clearTimeout(state.closeTimer));
    card.addEventListener("pointerleave", (ev) => scheduleLeave(ev, 45));
    rail.addEventListener("click", (ev) => {
      const idx = Math.round(cursorFromPointer(side, ev.clientY));
      sendInput({ active_slot: idx }, true);
      document.querySelectorAll(`.turn[data-slot="${idx}"]`).forEach((el) => {
        el.scrollIntoView({ block: "nearest", behavior: state.reduceMotion ? "auto" : "smooth" });
      });
    });
    rail.addEventListener("keydown", (ev) => {
      const last = state.turns.length - 1;
      let cur = state.kbdSlot[side];
      if (ev.key === "ArrowUp") cur = Math.max(0, cur - 1);
      else if (ev.key === "ArrowDown") cur = Math.min(last, cur + 1);
      else if (ev.key === "Home") cur = 0;
      else if (ev.key === "End") cur = last;
      else if (ev.key === "Enter" || ev.key === " ") { sendInput({ active_slot: cur }, true); ev.preventDefault(); return; }
      else if (ev.key === "Escape") { clearHoverNow(); ev.preventDefault(); return; }
      else return;
      ev.preventDefault();
      state.kbdSlot[side] = cur;
      pushHover(cur, true);
    });
  }

  return { wireRail, hideCards };
}
