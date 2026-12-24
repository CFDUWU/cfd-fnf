(() => {
  const T = window.__TAURI__;
  if (!T) {
    document.addEventListener('DOMContentLoaded', () => {
      document.body.innerHTML = '<p style="padding:40px;color:#f5555d">Интерфейс нужно запускать через Tauri (npm run dev), а не открывать в браузере.</p>';
    });
    return;
  }
  const invoke = (cmd, args) => T.core.invoke(cmd, args).catch(e => {
    throw new Error(typeof e === 'string' ? e : (e && e.message) || String(e));
  });
  const on = (ev, cb) => { T.event.listen(ev, e => cb(e.payload)); };
  const fileUrl = p => (p ? T.core.convertFileSrc(p) : null);

  T.event.listen('install:stage', e => window.api._stage && window.api._stage(e.payload));
  window.api = {
    state: () => invoke('state_get'),
    setSettings: patch => invoke('settings_set', { patch }),
    createInstance: d => invoke('instance_create', { d }),
    deleteInstance: id => invoke('instance_delete', { id }),
    gbBrowse: a => invoke('gb_browse', { a }),
    gbDetails: id => invoke('gb_details', { id }),
    gbInstall: a => invoke('gb_install', { a }),
    engineVersions: engine => invoke('engine_versions', { engine }),
    onStage: cb => { api._stage = cb; },
    setModFlag: a => invoke('mod_flag', { a }),
    removeMod: a => invoke('mod_remove', { a }),
    openFolder: (id, modId) => invoke('open_folder', { d: { id, modId: modId ?? null } }),
    modSizes: id => invoke('mod_sizes', { id }),
    instSizes: () => invoke('inst_sizes'),
    rescanMods: id => invoke('mods_rescan', { id }),
    localImport: a => invoke('local_import', { a }),
    dlList: () => invoke('dl_list'),
    dlAct: d => invoke('dl_act', { d }),
    onDl: cb => on('dl:update', cb),
    onGame: cb => on('game:state', cb),
    play: id => invoke('game_play', { id }),
    playOpponent: id => invoke('game_play_opponent', { id }),
    getLog: id => invoke('log_get', { id }),
    setInstanceKeys: d => invoke('inst_keys', { d }),
    applyKeysAll: () => invoke('keys_apply_all'),
    musicAdd: () => invoke('music_add'),
    musicUrl: id => invoke('music_url', { id }).then(fileUrl),
    musicBuy: id => invoke('music_buy', { id }),
    musicRemove: id => invoke('music_remove', { id }),
    openUrl: u => invoke('open_url', { u }),
    onToast: cb => on('toast', cb),
    onChanged: cb => on('state:changed', () => cb()),
    skinsList: id => invoke('skins_list', { id }),
    skinsSet: d => invoke('skins_set', { d }),
    calibratorSkins: () => invoke('calibrator_skins'),
    calibratorSkin: id => invoke('calibrator_skin', { id }),
    calibratorLoad: () => invoke('calibrator_load'),
    calibratorSave: (id, data) => invoke('calibrator_save', { id, data }),
    songList: () => invoke('song_list'),
    songCreate: d => invoke('song_create', { d }),
    songGet: id => invoke('song_get', { id }),
    songSave: p => invoke('song_save', { p }),
    songDelete: id => invoke('song_delete', { id }),
    songAudio: d => invoke('song_audio', { d }),
    songUrl: d => invoke('song_url', { d }).then(fileUrl),
    songExport: d => invoke('song_export', { d }),
    lobbyHost: d => invoke('lobby_host', { d }),
    lobbyJoin: d => invoke('lobby_join', { d }),
    lobbyReady: on_ => invoke('lobby_ready', { on: on_ }),
    lobbyStart: () => invoke('lobby_start'),
    lobbyLeave: () => invoke('lobby_leave'),
    lobbySync: () => invoke('lobby_sync'),
    lobbySongs: instId => invoke('lobby_songs', { instId: instId ?? null }),
    lobbyConfig: d => invoke('lobby_config', { d }),
    lobbyRoundReset: () => invoke('lobby_round_reset'),
    onLobby: cb => on('lobby:state', cb),
    onLobbyStart: cb => on('lobby:start', cb),
    onLobbyError: cb => on('lobby:error', cb),
    shopCatalog: () => invoke('shop_catalog'),
    shopOpen: kind => invoke('shop_open', { kind }),
    shopBuy: d => invoke('shop_buy', { d }),
    wallpaperSet: () => invoke('wallpaper_set'),
    wallpaperClear: () => invoke('wallpaper_clear'),
    wallpaperUrl: () => invoke('wallpaper_path').then(fileUrl),
    gamesDirSet: () => invoke('games_dir_set'),
    win: a => invoke('win', { a })
  };
})();
