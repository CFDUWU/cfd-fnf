-- CFD-SCORE-WRAPPER: очки, мультиплеер и дуэль для Psych Engine 0.4.x.
-- Оригинальный script.lua переименован в script.cfd_orig.lua и загружается ниже.
-- Этот файл создаётся лаунчером; при выключении очков оригинал возвращается на место.
local cfdDir = '__DIR__'
local function cfd_debug_on()
	local f = io.open(cfdDir .. 'cfd_scores/cfd_debug_on', 'r')
	if not f then return false end
	local t = f:read('*a')
	f:close()
	return t ~= nil and t:find('1', 1, true) ~= nil
end
local cfdDebug = cfd_debug_on()
local cfdOrigPath = '__ORIG__'
local cfdSaved = false
local cfdMatchSaved = false
local cfdHasOpp = false
local cfdNextLive = 0
local cfdOpp = nil
local cfdKeyTags = {}

local cfdSessId = ''
local cfdSessMode = ''
local cfdMulti = false
local cfdAuto = false
local cfdOpponent = false
local cfdHolding = false
local cfdStarted = false
local cfdGoTimer = -1
local cfdReadyWritten = false
local cfdOverlayReady = false
local cfdSessionRead = false
local cfdOppSetupDone = false
local cfdOppActive = false
local cfdOppDbg = 0
local cfdOppHasSuffix = false
local cfdOppHasGfNote = false
local cfdOppHudDone = false
local cfdOppCustomBar = false

local function cfd_log(msg)
	if not cfdDebug then return end
	pcall(function()
		local f = io.open(cfdDir .. 'cfd_scores/cfd_debug.txt', 'a')
		if f then
			f:write(tostring(msg) .. '\n')
			f:close()
		end
	end)
	pcall(function() debugPrint('[CFD] ' .. tostring(msg)) end)
end

-- 1. Загружаем оригинальный script.lua и запоминаем его обработчики.
local cfdOrig = {}
local cfdLoadOk, cfdLoadErr = true, nil
if cfdOrigPath ~= '' then
	cfdLoadOk, cfdLoadErr = pcall(function() dofile(cfdOrigPath) end)
end
for _, n in ipairs({'onCreate', 'onCreatePost', 'onStartCountdown', 'onUpdate', 'onUpdatePost', 'onEndSong', 'onDestroy', 'goodNoteHit', 'opponentNoteHit', 'noteMiss', 'noteMissPress'}) do
	cfdOrig[n] = _G[n]
end

local function cfd_q(s)
	s = tostring(s or '')
	s = s:gsub('[%c"\\]', ' ')
	return s
end

local function cfd_read(path)
	local f = io.open(path, 'r')
	if not f then return nil end
	local t = f:read('*a')
	f:close()
	return t
end

local function cfd_write(path, text)
	local f = io.open(path, 'w')
	if not f then return false end
	f:write(text)
	f:close()
	return true
end

local function cfd_num(v, def)
	if type(v) == 'number' and v == v then return v end
	if type(v) == 'string' then
		local n = tonumber(v)
		if n then return n end
	end
	return def or 0
end

local function cfd_str_field(txt, key)
	if not txt then return '' end
	local m = txt:match('"' .. key .. '"%s*:%s*"([^"]*)"')
	return m or ''
end

local function cfd_num_field(txt, key, def)
	if not txt then return def or 0 end
	local m = txt:match('"' .. key .. '"%s*:%s*(%-?[%d%.]+)')
	return tonumber(m) or def or 0
end

local function cfd_bool_field(txt, key, def)
	if not txt then return def end
	local m = txt:match('"' .. key .. '"%s*:%s*(%a+)')
	if m == 'true' then return true end
	if m == 'false' then return false end
	return def
end

local function cfd_load_session()
	if cfdSessionRead then return end
	cfdSessionRead = true
	local txt = cfd_read(cfdDir .. 'cfd_scores/session.json')
	if not txt then return end
	cfdSessId = cfd_str_field(txt, 'id')
	cfdSessMode = cfd_str_field(txt, 'mode')
	cfdMulti = cfd_bool_field(txt, 'multi', false)
	cfdAuto = cfd_bool_field(txt, 'autoStart', false)
	cfdOpponent = cfd_bool_field(txt, 'opponentMode', false)
end

local function cfd_get(name, def)
	local ok, v = pcall(getProperty, name)
	if ok and v ~= nil then return v end
	return def
end

local function cfd_class(name, var)
	local ok, v = pcall(getPropertyFromClass, name, var)
	if ok then return v end
	return nil
end

local function cfd_mod_folder()
	local v = cfd_class('Mods', 'currentModDirectory')
	if type(v) == 'string' and v ~= '' and v ~= 'null' then return v end
	v = cfd_class('Paths', 'currentModDirectory')
	if type(v) == 'string' and v ~= '' and v ~= 'null' then return v end
	return ''
end

local function cfd_diff()
	local d = difficultyName
	if type(d) == 'string' and d ~= '' then return d end
	local idx = cfd_class('PlayState', 'storyDifficulty')
	if type(idx) == 'number' then
		local names = {'Easy', 'Normal', 'Hard'}
		return names[idx + 1] or tostring(idx)
	end
	if difficulty ~= nil then return tostring(difficulty) end
	return ''
end

local function cfd_skip()
	local bot = cfd_class('PlayState', 'cpuControlled')
	if bot == nil then bot = botPlay end
	if bot then return true end
	local prac = cfd_class('PlayState', 'practiceMode')
	if prac then return true end
	return false
end

local function cfd_acc()
	local r = cfd_num(rating, 0) * 100
	if r < 0 then r = 0 end
	if r > 100 then r = 100 end
	return r
end

local function cfd_keys()
	local k = 0
	local ok, v
	ok, v = pcall(keyPressed, 'left'); if ok and v then k = k + 1 end
	ok, v = pcall(keyPressed, 'down'); if ok and v then k = k + 2 end
	ok, v = pcall(keyPressed, 'up'); if ok and v then k = k + 4 end
	ok, v = pcall(keyPressed, 'right'); if ok and v then k = k + 8 end
	return k
end

local function cfd_cur_score()
	local sc = cfd_num(score, 0)
	if sc == 0 then sc = cfd_num(cfd_get('songScore', 0), 0) end
	return math.floor(sc)
end

local function cfd_cur_misses()
	local ms = cfd_num(misses, 0)
	if ms == 0 then ms = cfd_num(cfd_get('songMisses', 0), 0) end
	return math.floor(ms)
end

-- opponent-mode: меняем местами только управление (игрок играет левую сторону,
-- CPU — правую). Персонажи и чарты остаются на своих местах, как в Codename Engine.
local cfdOppDirs = {'LEFT', 'DOWN', 'UP', 'RIGHT'}

local function cfd_opp_dir_name(n)
	local i = math.floor(math.abs(tonumber(n) or 0)) % 4
	return cfdOppDirs[i + 1] or 'LEFT'
end

local function cfd_opp_play(who, anim)
	if not anim or anim == '' then return end
	if type(playAnim) == 'function' then
		local ok = pcall(playAnim, who, anim, true, false, 0)
		if ok and cfd_get(who .. '.animation.curAnim.name', '') == anim then return end
	end
	if type(characterPlayAnim) == 'function' then
		local ok = pcall(characterPlayAnim, who, anim, true)
		if ok and cfd_get(who .. '.animation.curAnim.name', '') == anim then return end
	end
	pcall(objectPlayAnimation, who, anim, true)
	if cfdOppDbg <= 8 then
		cfdOppDbg = cfdOppDbg + 1
		cfd_log('opp play ' .. tostring(who) .. ' ' .. tostring(anim) .. ' cur=' .. tostring(cfd_get(who .. '.animation.curAnim.name', '?')))
	end
end

local function cfd_opp_dance(who)
	if type(characterDance) == 'function' then
		local ok = pcall(characterDance, who)
		if ok then return end
	end
	if type(playAnim) == 'function' then pcall(playAnim, who, 'idle', true) end
end

local function cfd_opp_note_prop(index, prop, def)
	if index == nil then return def end
	local ok, v = pcall(getPropertyFromGroup, 'notes', index, prop)
	if ok and v ~= nil then return v end
	return def
end

local function cfd_opp_note_anim(who, index, direction, note_type, is_sustain, is_miss)
	local dir = cfd_opp_dir_name(direction)
	local suffix = ''
	if cfdOppHasSuffix then
		local ns = cfd_opp_note_prop(index, 'animSuffix', '')
		if type(ns) == 'string' and ns:sub(1, 1) == '-' and #ns <= 16 then suffix = ns end
	end
	if suffix == '' and type(note_type) == 'string' and note_type == 'Alt Animation' then suffix = '-alt' end
	local gf_note = cfdOppHasGfNote and cfd_opp_note_prop(index, 'gfNote', false) == true
	if gf_note or (type(note_type) == 'string' and note_type == 'GF Sing') then who = 'gf' end
	local anim
	if is_miss then
		anim = 'sing' .. dir .. 'miss' .. suffix
	else
		anim = 'sing' .. dir .. suffix
		if is_sustain then
			local cur = cfd_get(who .. '.animation.curAnim.name', '')
			if cur == anim or cur == (anim .. '-hold') or cur == (anim .. '-hold-loop') then
				return
			end
		end
	end
	cfd_opp_play(who, anim)
	pcall(setProperty, who .. '.holdTimer', 0)
end

local function cfd_opp_flip_group(group)
	local n = tonumber(cfd_get(group .. '.length', 0)) or 0
	if n <= 0 then
		local ok, arr = pcall(getProperty, group)
		if ok and type(arr) == 'table' then n = #arr end
	end
	for i = 0, n - 1 do
		local ok, mp = pcall(getPropertyFromGroup, group, i, 'mustPress')
		if ok and mp ~= nil then
			pcall(setPropertyFromGroup, group, i, 'mustPress', not mp)
			pcall(setPropertyFromGroup, group, i, 'noAnimation', true)
			pcall(setPropertyFromGroup, group, i, 'noMissAnimation', true)
		end
	end
end

local function cfd_setup_opponent()
	if cfdOppSetupDone then return end
	if not cfdOpponent then cfdOppSetupDone = true; return end
	local probe_ok, probe = pcall(getPropertyFromGroup, 'playerStrums', 0, 'x')
	if not probe_ok or probe == nil then return end
	cfdOppSetupDone = true
	local ok, err = pcall(function()
		do
			local n0 = tonumber(cfd_get('unspawnNotes.length', 0)) or 0
			if n0 > 0 then
				local ok1, v1 = pcall(getPropertyFromGroup, 'unspawnNotes', 0, 'animSuffix')
				cfdOppHasSuffix = ok1 and type(v1) == 'string' and v1:sub(1, 1) == '-'
				local ok2, v2 = pcall(getPropertyFromGroup, 'unspawnNotes', 0, 'gfNote')
				cfdOppHasGfNote = ok2 and type(v2) == 'boolean'
			end
		end
		for i = 0, 3 do
			local okp, px = pcall(getPropertyFromGroup, 'playerStrums', i, 'x')
			local oko, ox = pcall(getPropertyFromGroup, 'opponentStrums', i, 'x')
			if okp and oko and px ~= nil and ox ~= nil then
				pcall(setPropertyFromGroup, 'playerStrums', i, 'x', ox)
				pcall(setPropertyFromGroup, 'opponentStrums', i, 'x', px)
			end
		end
		cfd_opp_flip_group('unspawnNotes')
		cfd_opp_flip_group('notes')
	end)
	if ok then
		cfdOppActive = true
		cfd_log('opponent mode: controls swapped (notes=' .. tostring(cfd_get('unspawnNotes.length', '?')) .. ')')
	else
		cfd_log('opponent setup error: ' .. tostring(err))
	end
end

local function cfd_opp_colors_arr(who)
	local ok, arr = pcall(getProperty, who .. '.healthColorArray')
	if ok and type(arr) == 'table' and type(arr[1]) == 'number' and type(arr[2]) == 'number' and type(arr[3]) == 'number' then
		return arr
	end
	return nil
end

local function cfd_opp_hex(arr, def)
	if not arr or arr[1] == nil or arr[2] == nil or arr[3] == nil then return def end
	return string.format('%02X%02X%02X', math.floor(tonumber(arr[1]) or 0), math.floor(tonumber(arr[2]) or 0), math.floor(tonumber(arr[3]) or 0))
end

local function cfd_update_opponent_hud()
	if not cfdOppCustomBar then return end
	pcall(function()
		local hp = tonumber(cfd_get('health', 1)) or 1
		local pct = (hp / 2) * 100
		if pct < 0 then pct = 0 end
		if pct > 100 then pct = 100 end
		local hx = tonumber(cfd_get('healthBar.x', 0)) or 0
		pcall(setProperty, 'cfdHpFill.x', hx)
		pcall(setProperty, 'cfdHpFill.scale.x', math.max(0.001, pct / 100))
		local vis = cfd_get('healthBarBG.visible', true) ~= false
		pcall(setProperty, 'cfdHpEmpty.visible', vis)
		pcall(setProperty, 'cfdHpFill.visible', vis)
		-- Скрытая родная полоска отвязана от parent и получает зеркальный percent (100 - pct):
		-- движок сам ставит иконки и их кадры по границе, и они совпадают с зеркальным заполнением.
		pcall(setProperty, 'healthBar.percent', 100 - pct)
	end)
end

-- opponent-mode: в HUD игрок — KAPI (слева), поэтому полоска ХП зеркалится:
-- здоровье игрока (цвет KAPI) слева, соперник (BF) справа; оригинальные иконки KAPI/BF остаются на местах.
local function cfd_setup_opponent_hud()
	if cfdOppHudDone then return end
	if not cfdOpponent then cfdOppHudDone = true; return end
	if cfd_get('healthBar.x', nil) == nil then return end
	cfdOppHudDone = true
	local ok, err = pcall(function()
		local bfHex = cfd_opp_hex(cfd_opp_colors_arr('boyfriend'), '66FF33')
		local dadHex = cfd_opp_hex(cfd_opp_colors_arr('dad'), 'FF0000')
		local hx = tonumber(cfd_get('healthBar.x', 0)) or 0
		local hy = tonumber(cfd_get('healthBar.y', 0)) or 0
		local hw = tonumber(cfd_get('healthBar.width', 10)) or 10
		local hh = tonumber(cfd_get('healthBar.height', 10)) or 10
		if hw <= 1 or hh <= 1 then
			hx = tonumber(cfd_get('healthBarBG.x', 0)) or 0
			hy = tonumber(cfd_get('healthBarBG.y', 0)) or 0
			hw = (tonumber(cfd_get('healthBarBG.width', 100)) or 100) - 8
			hh = (tonumber(cfd_get('healthBarBG.height', 20)) or 20) - 8
		end
		local w = math.floor(hw)
		local h = math.floor(hh)
		if w <= 0 or h <= 0 then return end
		-- Psych 0.4.x: своей функции смены цветов нет — рисуем полоску поверх оригинальной.
		-- (в 0.5+/1.0 тоже используем её, чтобы развернуть заполнение влево, к игроку)
		pcall(makeLuaSprite, 'cfdHpEmpty', '', hx, hy)
		pcall(makeGraphic, 'cfdHpEmpty', w, h, bfHex)
		pcall(setObjectCamera, 'cfdHpEmpty', 'camHUD')
		pcall(setProperty, 'cfdHpEmpty.origin.x', 0)
		pcall(setProperty, 'cfdHpEmpty.origin.y', 0)
		pcall(addLuaSprite, 'cfdHpEmpty', true)
		pcall(makeLuaSprite, 'cfdHpFill', '', hx, hy)
		pcall(makeGraphic, 'cfdHpFill', w, h, dadHex)
		pcall(setObjectCamera, 'cfdHpFill', 'camHUD')
		pcall(setProperty, 'cfdHpFill.origin.x', 0)
		pcall(setProperty, 'cfdHpFill.origin.y', 0)
		pcall(addLuaSprite, 'cfdHpFill', true)
		if type(getObjectOrder) == 'function' then
			local hpos = getObjectOrder('healthBar')
			if type(hpos) == 'number' and hpos >= 0 then
				pcall(setObjectOrder, 'cfdHpEmpty', hpos)
				pcall(setObjectOrder, 'cfdHpFill', hpos + 1)
			end
		end
		pcall(setProperty, 'healthBar.visible', false)
		pcall(setProperty, 'healthBar.parent', nil)
		cfdOppCustomBar = true
		cfd_update_opponent_hud()
		if cfdDebug then cfd_log('opponent hud swapped') end
	end)
	if not ok and cfdDebug then cfd_log('opponent hud err ' .. tostring(err)) end
end

local function cfd_opp_good_hit(id, direction, note_type, is_sustain)
	if not cfdOppActive then return end
	local ok, err = pcall(cfd_opp_note_anim, 'dad', id, direction, note_type, is_sustain == true, false)
	if not ok then cfd_log('opp good err ' .. tostring(err)) end
end

local function cfd_opp_opponent_hit(id, direction, note_type, is_sustain)
	if not cfdOppActive then return end
	local ok, err = pcall(cfd_opp_note_anim, 'boyfriend', id, direction, note_type, is_sustain == true, false)
	if not ok then cfd_log('opp opp err ' .. tostring(err)) end
end

local function cfd_opp_miss(id, direction, note_type)
	if not cfdOppActive then return end
	pcall(function()
		local dir = cfd_opp_dir_name(direction)
		local miss = 'sing' .. dir .. 'miss'
		local bf_cur = cfd_get('boyfriend.animation.curAnim.name', '')
		if bf_cur == miss or bf_cur == (miss .. '-alt') then cfd_opp_dance('boyfriend') end
		cfd_opp_note_anim('dad', id, direction, note_type, false, true)
	end)
end

local function cfd_opp_miss_press(direction)
	if not cfdOppActive then return end
	pcall(function()
		local dir = cfd_opp_dir_name(direction)
		local miss = 'sing' .. dir .. 'miss'
		local bf_cur = cfd_get('boyfriend.animation.curAnim.name', '')
		cfd_opp_note_anim('dad', nil, direction, '', false, true)
		if bf_cur == miss then cfd_opp_dance('boyfriend') end
	end)
end

local function cfd_create_overlay()
	if cfdOverlayReady then return end
	if cfdSessMode ~= 'duel' then return end
	cfdOverlayReady = true
	local names = {'cfdKeyL', 'cfdKeyD', 'cfdKeyU', 'cfdKeyR'}
	local imgs = {'cfd_key_left', 'cfd_key_down', 'cfd_key_up', 'cfd_key_right'}
	for i = 1, 4 do
		local tag = names[i]
		pcall(function()
			makeLuaSprite(tag, imgs[i], 8 + (i - 1) * 40, 12)
			scaleObject(tag, 0.36, 0.36)
			setProperty(tag .. '.alpha', 0.28)
			addLuaSprite(tag, true)
			setObjectCamera(tag, 'camHUD')
			cfdKeyTags[i] = tag
		end)
	end
end

local function cfd_update_overlay()
	if cfdSessMode ~= 'duel' then return end
	local txt = cfd_read(cfdDir .. 'cfd_scores/opp.json')
	if not txt then return end
	local keys = math.floor(cfd_num_field(txt, 'keys', 0))
	for i = 1, 4 do
		local tag = cfdKeyTags[i]
		if tag then
			local bit = 2 ^ (i - 1)
			local on = (math.floor(keys / bit) % 2) == 1
			pcall(setProperty, tag .. '.alpha', on and 1 or 0.28)
		end
	end
end

local function cfd_save()
	if cfdSaved then return end
	cfd_load_session()
	local sc = cfd_cur_score()
	local ms = cfd_cur_misses()
	local acc = cfd_acc()
	if not cfdMatchSaved and cfdSessId ~= '' then
		local ok = cfd_write(cfdDir .. 'cfd_scores/match_result.json', string.format('{"id":"%s","score":%d,"misses":%d,"acc":%.1f,"failed":false}', cfd_q(cfdSessId), sc, ms, acc))
		if ok then cfdMatchSaved = true end
	end
	if cfd_skip() then cfd_log('skip bot/practice'); return end
	if sc <= 0 then cfd_log('zero score sc=' .. tostring(sc) .. ' songScore=' .. tostring(cfd_get('songScore', 'nil'))); return end
	local stamp = os.time and os.time() or 0
	local path = cfdDir .. 'cfd_scores/' .. stamp .. '_' .. math.random(0, 999999) .. '.json'
	local json = string.format('{"song":"%s","diff":"%s","score":%d,"misses":%d,"acc":%.1f,"folder":"%s"}',
		cfd_q(songName), cfd_q(cfd_diff()), sc, ms, acc, cfd_q(cfd_mod_folder()))
	local ok = cfd_write(path, json)
	cfd_log('write ok=' .. tostring(ok) .. ' path=' .. path .. ' json=' .. json)
	if ok then
		cfdSaved = true
	end
end

-- 2. Обёртки: сначала вызываем оригинал, потом наш код, возврат оригинала сохраняем.
function onCreate(...)
	cfd_log('onCreate: io=' .. tostring(io) .. ' os=' .. tostring(os) .. ' dofile=' .. tostring(dofile) .. ' origLoad=' .. tostring(cfdLoadOk) .. ' err=' .. tostring(cfdLoadErr))
	local r
	if cfdOrig.onCreate then r = cfdOrig.onCreate(...) end
	cfd_load_session()
	cfd_setup_opponent_hud()
	cfdHasOpp = cfd_read(cfdDir .. 'cfd_scores/opp.json') ~= nil
	return r
end

function onCreatePost(...)
	local r
	if cfdOrig.onCreatePost then r = cfdOrig.onCreatePost(...) end
	cfd_load_session()
	cfd_setup_opponent()
	cfd_setup_opponent_hud()
	if cfdSessMode == 'duel' then cfd_create_overlay() end
	return r
end

function onStartCountdown(...)
	local r = nil
	if cfdOrig.onStartCountdown then r = cfdOrig.onStartCountdown(...) end
	cfd_load_session()
	if r == (Function_Stop or 1) then return r end
	if cfdMulti and cfdAuto and not cfdStarted then
		cfdHolding = true
		if not cfdReadyWritten and cfdSessId ~= '' then
			cfdReadyWritten = cfd_write(cfdDir .. 'cfd_scores/session_ready.json', string.format('{"id":"%s","ready":true}', cfd_q(cfdSessId)))
		end
		return Function_Stop or 1
	end
	return r
end

function onUpdate(elapsed)
	cfd_load_session()
	cfd_setup_opponent()
	cfd_setup_opponent_hud()
	cfd_update_opponent_hud()
	local r
	if cfdOrig.onUpdate then r = cfdOrig.onUpdate(elapsed) end
	cfd_create_overlay()
	local dt = elapsed or 0
	if cfdHolding and not cfdStarted then
		if not cfdReadyWritten and cfdSessId ~= '' then
			cfdReadyWritten = cfd_write(cfdDir .. 'cfd_scores/session_ready.json', string.format('{"id":"%s","ready":true}', cfd_q(cfdSessId)))
		end
		if cfdGoTimer < 0 then
			local gt = cfd_read(cfdDir .. 'cfd_scores/session_go.json')
			if gt and cfd_str_field(gt, 'id') == cfdSessId then
				cfdGoTimer = cfd_num_field(gt, 'delay', 2.5)
			end
		else
			cfdGoTimer = cfdGoTimer - dt
			if cfdGoTimer <= 0 then
				cfdHolding = false
				cfdStarted = true
				pcall(startCountdown)
			end
		end
	end
	if cfdNextLive <= 0 then
		cfdNextLive = 0.1
		if cfdMulti and cfdSessId ~= '' then
			local sc = cfd_cur_score()
			local ms = cfd_cur_misses()
			local acc = cfd_acc()
			local keys = cfd_keys()
			cfd_write(cfdDir .. 'cfd_scores/live.json', string.format('{"id":"%s","score":%d,"misses":%d,"acc":%.1f,"keys":%d}', cfd_q(cfdSessId), sc, ms, acc, keys))
		elseif cfdHasOpp then
			local sc = cfd_cur_score()
			local ms = cfd_cur_misses()
			local acc = cfd_acc()
			cfd_write(cfdDir .. 'cfd_scores/live.json', string.format('{"score":%d,"misses":%d,"acc":%.1f}', sc, ms, acc))
		end
		cfd_update_overlay()
	else
		cfdNextLive = cfdNextLive - dt
	end
	return r
end

function onUpdatePost(elapsed)
	local r
	if cfdOrig.onUpdatePost then r = cfdOrig.onUpdatePost(elapsed) end
	-- onUpdate вызывается до расчёта позиций иконок в Psych, поэтому зеркальный сдвиг делаем здесь, после движка.
	cfd_update_opponent_hud()
	return r
end

function onEndSong()
	cfd_log('onEndSong ENTRY: score=' .. tostring(score) .. ' songScore=' .. tostring(cfd_get('songScore', 'nil')) .. ' misses=' .. tostring(misses) .. ' songMisses=' .. tostring(cfd_get('songMisses', 'nil')) .. ' songName=' .. tostring(songName) .. ' diff=' .. tostring(difficulty) .. ' botPlay=' .. tostring(botPlay) .. ' cpuControlled=' .. tostring(cfd_get('cpuControlled', 'nil')) .. ' practiceMode=' .. tostring(cfd_get('practiceMode', 'nil')) .. ' Function_Stop=' .. tostring(Function_Stop) .. ' Function_Continue=' .. tostring(Function_Continue))
	local r
	if cfdOrig.onEndSong then
		local ok, res = pcall(cfdOrig.onEndSong)
		if ok then r = res else cfd_log('orig onEndSong error ' .. tostring(res)) end
	end
	if r == nil then r = Function_Continue or 0 end
	cfd_log('onEndSong: r=' .. tostring(r) .. ' (Function_Stop=' .. tostring(Function_Stop) .. ')')
	if r ~= (Function_Stop or 1) then
		cfd_log('onEndSong: calling cfd_save')
		local ok, err = pcall(cfd_save)
		if not ok then cfd_log('cfd_save pcall error ' .. tostring(err)) end
	else
		cfd_log('onEndSong: skipped save because r == Function_Stop')
	end
	return r
end

function onDestroy()
	local r
	if cfdOrig.onDestroy then r = cfdOrig.onDestroy() end
	return r
end

function goodNoteHit(id, direction, noteType, isSustainNote)
	local r
	if cfdOrig.goodNoteHit then r = cfdOrig.goodNoteHit(id, direction, noteType, isSustainNote) end
	cfd_opp_good_hit(id, direction, noteType, isSustainNote)
	return r
end

function opponentNoteHit(id, direction, noteType, isSustainNote)
	local r
	if cfdOrig.opponentNoteHit then r = cfdOrig.opponentNoteHit(id, direction, noteType, isSustainNote) end
	cfd_opp_opponent_hit(id, direction, noteType, isSustainNote)
	return r
end

function noteMiss(id, direction, noteType, isSustainNote)
	local r
	if cfdOrig.noteMiss then r = cfdOrig.noteMiss(id, direction, noteType, isSustainNote) end
	cfd_opp_miss(id, direction, noteType)
	return r
end

function noteMissPress(direction)
	local r
	if cfdOrig.noteMissPress then r = cfdOrig.noteMissPress(direction) end
	cfd_opp_miss_press(direction)
	return r
end
