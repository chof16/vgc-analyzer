// Thin controls/transport adapter. Showdown's Battle owns all battle interpretation and animation.
'use strict';
(() => {
  installLocalFormLabels(PokemonSprite);
  // Use an upstream CC0 effect where the optional bone image has no established license.
  if (BattleEffects.bone) BattleEffects.bone.url = BattleEffects.wisp?.url || '/showdown/fx/ball.png';
  BattleScene.prototype.preloadImage = () => {}; // local assets load on demand; no remote GIF/audio preloads
  // Keep the bundled background selection, then use modern GIF slot/statbar
  // geometry. This is presentation only; the recorded battle generation stays intact.
  const updateSceneGeneration = BattleScene.prototype.updateGen;
  BattleScene.prototype.updateGen = function () {
    updateSceneGeneration.call(this);
    this.gen = 6;
  };
  // This document owns a dedicated, incognito presentation webview. Its native
  // receiver accepts only bounded presentation events and owns no app services.
  // Do not nest the renderer in an opaque iframe: WebKit throttles that frame
  // before user interaction, including when native controls start playback.
  const send = message => {
    const encoded = JSON.stringify(message.type === 'ready' ? message : { ...message, session });
    if (new TextEncoder().encode(encoded).length <= 65536) window.ipc.postMessage(encoded);
  };
  let battle, turns = [], omitted = 0, missingArtwork = 0, session = null;
  let series = null, score = null;
  const teams = { p1: { roster: [], sheet: false }, p2: { roster: [], sheet: false } };
  const spriteFor = species => {
    const entry = Dex.species.get(species), id = entry.spriteid || entry.id;
    return `/showdown/sprites/gen5/${/^[a-z0-9-]{1,100}$/.test(id) ? id : '0'}.png`;
  };
  // Recognize only the server's fixed BO-series templates. Never parse/render imported HTML.
  const seriesPattern = /^\|uhtml(?:change)?\|bestof\|<h2><strong>Game ([1-9][0-9]?)<\/strong> of <a href="\/game-bestof([3579])-[a-z0-9-]{1,240}">a best-of-\2<\/a><\/h2>$/;
  const scorePattern = /^\|html\|<table width="100%"><tr><td align="left">([^<>|]{1,128})<\/td><td align="right">([^<>|]{1,128})(?:<\/td>)?<\/tr><tr><td align="left">((?:<i class="fa fa-circle(?:-o)?"><\/i> ){1,5})<\/td><td align="right">((?:<i class="fa fa-circle(?:-o)?"><\/i> ){1,5})(?:<\/td>)?<\/tr><\/table>$/;
  let ready = false, failed = false, lastState = '';
  function clear() {
    ready = false;
    const previous = battle;
    battle = null;
    if (previous) {
      previous.subscription = null;
      previous.pause();
    }
    previous?.destroy();
    $('#battle, #log').empty();
    // Upstream clears onscroll but leaves its onclick closure on the shared log.
    logElement.onclick = null;
    logObserver.takeRecords();
    turns = []; omitted = 0; missingArtwork = 0;
    series = null; score = null;
    teams.p1 = { roster: [], sheet: false };
    teams.p2 = { roster: [], sheet: false };
    failed = false; lastState = '';
    latest.hidden = true;
  }
  const allowed = new Set(('gen gametype player teamsize tier rule rated clearpoke poke teampreview start turn upkeep switch drag replace detailschange faint swap move cant win tie ' +
    '-damage -heal -sethp -status -curestatus -cureteam -boost -unboost -setboost -swapboost -copyboost -clearboost -clearallboost -clearpositiveboost -clearnegativeboost -invertboost ' +
    '-weather -fieldstart -fieldend -fieldactivate -sidestart -sideend -swapsideconditions -start -end -singleturn -singlemove -activate -ability -endability -item -enditem ' +
    '-supereffective -resisted -immune -crit -miss -fail -notarget -hitcount -prepare -mustrecharge -nothing -waiting -combine -center -formechange -transform -mega -primal -burst -zpower -terastallize -anim').split(' '));
  const sendError = (reason = 'engine') => { failed = true; battle?.pause(); send({ type: 'error', reason }); };
  const state = () => {
    if (!ready || failed) return;
    const value = { type: 'state', index: battle.atQueueEnd ? turns.length + 1 : Math.max(0, turns.indexOf(battle.turn) + 1),
      total: turns.length + 1, totalTurns: turns.at(-1) ?? 0, turn: Math.max(0, battle.turn), playing: !battle.paused && !battle.atQueueEnd,
      ended: battle.atQueueEnd, omitted, missingArtwork, p1: battle.p1.name, p2: battle.p2.name, format: battle.tier };
    const encoded = JSON.stringify(value);
    if (encoded !== lastState) { lastState = encoded; send(value); }
  };
  function load(log) {
    // Input is already validated by Rust. These are additional presentation/isolation limits.
    if (typeof log !== 'string' || log.length > 2 * 1024 * 1024 || new TextEncoder().encode(log).length > 2 * 1024 * 1024) throw Error('Playback limit');
    const lines = log.split('\n');
    if (lines.length > 20_000) throw Error('Playback limit');
    const safe = [];
    for (const rawLine of lines) {
      const line = rawLine.replace(/\r$/, ''); // CRLF normalization is presentation-only
      if (!line.trim()) continue;
      if (line.length > 65_536 || !line.startsWith('|')) throw Error('Invalid protocol');
      const seriesMatch = line.match(seriesPattern), scoreMatch = line.match(scorePattern);
      if (seriesMatch) { series = { game: Number(seriesMatch[1]), bestOf: Number(seriesMatch[2]), p1Wins: null, p2Wins: null }; continue; }
      if (scoreMatch) { score = scoreMatch; continue; }
      const token = line.split('|', 2)[1];
      if (token === 'showteam') {
        // Preflight the packed grammar BEFORE upstream's unpacker touches it.
        const side = line.split('|', 3)[2], packed = line.slice(`|showteam|${side}|`.length);
        if (!Object.hasOwn(teams, side) || packed.length > 16_384 || /[<>"`\\\u0000-\u001f\u007f]/.test(packed)) throw Error('Invalid team sheet');
        const members = packed.split(']');
        if (!members.length || members.length > 6 || members.some(member => {
          const fields = member.split('|');
          return fields.length !== 12 || !fields[0] || fields.some(field => field.length > 512) || fields[4].split(',').length > 4
            || fields[6].split(',').length > 6 || fields[8].split(',').length > 6 || fields[11].split(',').length > 6
            || !/^[0-9,]*$/.test(fields[6]) || !/^[0-9,]*$/.test(fields[8]) || !/^(?:[1-9][0-9]?|100)?$/.test(fields[10]);
        })) throw Error('Invalid team sheet');
        const unpacked = Teams.unpack(packed);
        if (unpacked.length !== members.length) throw Error('Invalid team sheet');
        teams[side] = { sheet: true, roster: unpacked.map((set, index) => {
          const fields = members[index].split('|');
          // Export recorded public sheet fields only. EVs/IVs are training data,
          // not OTS information, even if a packed source contains them. Upstream
          // defaults are not observed facts. The original saved source is intact.
          const lines = [set.name ? `${set.name} (${set.species})` : set.species];
          const icon = Dex.items.get(set.item).spritenum;
          const item = fields[2] ? { name: set.item, icon: Number.isInteger(icon) && icon >= 0 && icon < 768 ? icon : 0 } : null;
          if (fields[3] && !['0', '1', 'H', 'S'].includes(fields[3])) lines.push(`Ability: ${set.ability}`);
          if (fields[5]) lines.push(`${set.nature} Nature`);
          if (fields[7]) lines.push(`Gender: ${fields[7]}`);
          if (fields[9]) lines.push('Shiny: Yes');
          if (fields[10]) lines.push(`Level: ${set.level}`);
          const misc = fields[11].split(',');
          for (const [i, label] of ['Happiness', 'Hidden Power type', 'Poké Ball', 'Gigantamax', 'Dynamax level', 'Tera type'].entries()) {
            if (misc[i]) lines.push(`${label}: ${misc[i]}`);
          }
          if (fields[4]) lines.push(...set.moves.map(move => `- ${move}`));
          return { species: set.species, details: lines.join('\n'), sprite: spriteFor(set.species), item };
        }) };
        continue; // Sheets are displayed as escaped text outside the renderer.
      }
      if (!allowed.has(token)) { omitted++; continue; }
      // No imported markup/attribute delimiters ever reach upstream's DOM-producing paths.
      if (/[<>"`\\\u0000-\u0008\u000b\u000c\u000e-\u001f]/.test(line)) throw Error('Unsupported playback text');
      if (token === 'player') {
        const fields = line.split('|');
        if (!['p1', 'p2'].includes(fields[2]) || fields[3] === undefined) throw Error('Unsupported player');
        // Showdown can announce an empty player slot before both players join.
        // Rust validates the final participant/outcome facts; placeholders are not names.
        if (fields[3] === '') { omitted++; continue; }
        safe.push(`|player|${fields[2]}|${fields[3]}`); // discard imported avatar paths
      } else safe.push(line);
      if (token === 'poke') {
        const [, , side, details] = line.split('|');
        if (!Object.hasOwn(teams, side) || !details) throw Error('Invalid preview roster');
        if (!teams[side].sheet) {
          if (teams[side].roster.length >= 6) throw Error('Invalid preview roster');
          const species = details.split(',')[0];
          teams[side].roster.push({ species, details: null, sprite: spriteFor(species), item: null });
        }
      }
      if (token === 'turn') {
        const turn = Number(line.split('|')[2]);
        if (!Number.isInteger(turn) || turn <= (turns.at(-1) ?? 0) || turn > 2000) throw Error('Unsupported turns');
        turns.push(turn);
      }
    }
    // Require an explicit generation and supported field; never guess doubles or generation.
    if (!safe.some(line => /^\|gen\|[1-9]$/.test(line)) || !safe.some(line => /^\|gametype\|(singles|doubles)$/.test(line))) throw Error('Missing battle context');
    const loadedSession = session;
    battle = new Battle({ $frame: $('#battle'), $logFrame: $('#log'), log: safe, paused: true, isReplay: true,
      subscription: event => {
        if (loadedSession !== session) return;
        if (event === 'error') sendError();
        else queueMicrotask(() => { if (loadedSession === session) state(); });
      } });
    battle.setMute(true);
    ready = true;
    battle.seekTurn(0);
    if (series && score && score[1] === BattleLog.escapeHTML(battle.p1.name) && score[2] === BattleLog.escapeHTML(battle.p2.name)) {
      series.p1Wins = (score[3].match(/fa-circle"/g) || []).length;
      series.p2Wins = (score[4].match(/fa-circle"/g) || []).length;
    }
    send({ type: 'context', teams, series });
    resize();
    state();
  }
  function command(message) {
    try {
      if (!message || typeof message !== 'object') return;
      if (message.type === 'load' || message.type === 'clear') {
        if (typeof message.session !== 'string' || !/^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/.test(message.session)) return;
        session = message.session;
        clear();
        if (message.type === 'load') load(message.log);
        return;
      }
      if (message.session !== session) return;
      if (!ready || failed) return;
      if (message.type === 'play') { if (battle.atQueueEnd) battle.seekTurn(0); battle.play(); }
      else if (message.type === 'pause') battle.pause();
      else if (message.type === 'seek' && Number.isInteger(message.index) && message.index >= 0 && message.index <= turns.length + 1) {
        battle.pause();
        battle.seekTurn(message.index === 0 ? 0 : message.index > turns.length ? Infinity : turns[message.index - 1]);
      }
      else if (message.type === 'turn' && Number.isInteger(message.index) && message.index >= 0 && message.index <= (turns.at(-1) ?? 0)) {
        battle.pause();
        battle.seekTurn(message.index === 0 ? 0 : turns.find(turn => turn >= message.index));
      }
      state();
    } catch (error) {
      const reasons = { 'Playback limit': 'limits', 'Invalid protocol': 'protocol', 'Unsupported playback text': 'text', 'Unsupported player': 'players', 'Unsupported turns': 'turns', 'Invalid team sheet': 'team_sheet', 'Invalid preview roster': 'preview', 'Missing battle context': 'format' };
      sendError(reasons[error?.message] ?? 'engine');
    }
  }
  Object.defineProperty(window, 'replayCommand', { value: command });
  document.addEventListener('error', event => {
    const image = event.target;
    if (!ready || !image.isConnected) return;
    if (image instanceof HTMLImageElement && !image.dataset.standardFallback) {
      const url = new URL(image.src, location.href);
      const cachedFallback = url.origin === location.origin && window.localPokemonFallbacks?.get(url.pathname);
      if (cachedFallback) {
        image.dataset.gifFallback = 'true';
        image.style.objectFit = 'contain';
        image.style.objectPosition = 'bottom center';
        image.src = cachedFallback;
        missingArtwork++; state(); return;
      }
      const shiny = url.origin === location.origin && url.pathname.match(/^\/showdown\/sprites\/(gen5(?:-back)?)-shiny\/([a-z0-9-]{1,100})\.png$/);
      if (shiny) {
        image.dataset.standardFallback = 'true';
        image.src = `/showdown/sprites/${shiny[1]}/${shiny[2]}.png`;
        missingArtwork++; state(); return;
      }
    }
    if (image instanceof HTMLImageElement && !image.dataset.fallback) {
      image.dataset.fallback = 'true'; image.src = '/showdown/sprites/gen5/0.png'; missingArtwork++; state();
    }
  }, true);
  document.addEventListener('click', event => { if (event.target.closest('a,button')) event.preventDefault(); }, true);
  document.addEventListener('keydown', event => {
    if (event.key === 'Escape') { event.preventDefault(); send({ type: 'focus_native' }); return; }
    if (!ready || failed || event.target.closest('button,input,summary,a')) return;
    const index = battle.atQueueEnd ? turns.length + 1 : Math.max(0, turns.indexOf(battle.turn) + 1);
    const keys = {
      ' ': { type: battle.paused || battle.atQueueEnd ? 'play' : 'pause' },
      ArrowLeft: { type: 'seek', index: Math.max(0, index - 1) },
      ArrowRight: { type: 'seek', index: Math.min(turns.length + 1, index + 1) },
      Home: { type: 'seek', index: 0 }, End: { type: 'seek', index: turns.length + 1 },
    };
    if (Object.hasOwn(keys, event.key)) { event.preventDefault(); command({ ...keys[event.key], session }); }
  });
  const logElement = document.getElementById('log'), latest = document.getElementById('latest');
  function followLog() {
    if (!battle) return;
    // Reuse upstream's follow/unfollow state, including its 30px bottom tolerance.
    battle.scene.log.updateScroll();
    latest.hidden = battle.scene.log.atBottom;
  }
  logElement.addEventListener('scroll', () => {
    // This listener is registered before upstream's onscroll handler at load time.
    latest.hidden = logElement.scrollHeight - logElement.scrollTop - logElement.clientHeight < 30;
  });
  latest.addEventListener('click', () => {
    if (!battle) return;
    battle.scene.log.atBottom = true;
    followLog();
  });
  const logObserver = new MutationObserver(followLog);
  logObserver.observe(logElement, { childList: true, subtree: true, characterData: true });
  const stage = document.getElementById('stage'), scene = document.getElementById('battle');
  const resize = () => {
    const scale = Math.min(stage.clientWidth / 640, stage.clientHeight / 360);
    scene.style.transform = `scale(${scale})`;
    scene.style.left = `${Math.max(0, (stage.clientWidth - 640 * scale) / 2)}px`;
    scene.style.top = `${Math.max(0, (stage.clientHeight - 360 * scale) / 2)}px`;
  };
  const stageObserver = new ResizeObserver(resize);
  stageObserver.observe(stage);
  resize();
  if (matchMedia('(prefers-reduced-motion: reduce)').matches) $.fx.off = true;
  window.addEventListener('pagehide', () => { session = null; clear(); logObserver.disconnect(); stageObserver.disconnect(); });
  if (typeof Battle !== 'function') sendError();
  else send({ type: 'ready' });
})();
