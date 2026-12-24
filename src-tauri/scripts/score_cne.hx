// CFD-FNF Лаунчер: очки, мультиплеер и дуэль (Codename Engine).
// Результаты пишутся в cfd_scores в корне сборки, их забирает лаунчер.
// Скрипт кладётся в assets/songs (базовые песни) и в mods/<мод>/songs (песни мода).
import sys.io.File;
import sys.FileSystem;
import flixel.text.FlxText;
import flixel.FlxG;
import haxe.Json;
import funkin.backend.scripting.Script;
import funkin.backend.assets.ModsFolder;

var cfdSaved = false;
var cfdMatchSaved = false;
var cfdOpp = null;
var cfdKeyTxt = null;
var cfdT = 0;
var cfdDir = '__DIR__';
var cfdSv = Script.staticVariables;

var cfdSessId = '';
var cfdSessMode = '';
var cfdMulti = false;
var cfdAuto = false;
var cfdOpponent = false;
var cfdHolding = false;
var cfdStarted = false;
var cfdGoTimer = -1;
var cfdReadyWritten = false;
var cfdSessionRead = false;
var cfdDebug = false;
var cfdDebugChecked = false;

function cfdDebugOn():Bool {
    if (cfdDebugChecked) return cfdDebug;
    cfdDebugChecked = true;
    try {
        if (FileSystem.exists(cfdDir + 'cfd_scores/cfd_debug_on')) {
            var t = File.getContent(cfdDir + 'cfd_scores/cfd_debug_on');
            if (t != null && t.indexOf('1') >= 0) cfdDebug = true;
        }
    } catch (e:Dynamic) {}
    return cfdDebug;
}

function cfdLog(msg) {
    if (!cfdDebugOn()) return;
    try {
        File.saveContent(cfdDir + 'cfd_scores/cfd_debug.txt', Std.string(msg) + '\n');
    } catch (e:Dynamic) {}
}

function cfdRead(path) {
    try {
        if (FileSystem.exists(path)) return File.getContent(path);
    } catch (e:Dynamic) {}
    return null;
}

function cfdWrite(path, text) {
    try {
        File.saveContent(path, text);
        return true;
    } catch (e:Dynamic) {}
    return false;
}

function cfdEsc(s) {
    s = Std.string(s);
    s = StringTools.replace(s, '\\', ' ');
    s = StringTools.replace(s, '"', ' ');
    s = StringTools.replace(s, '\n', ' ');
    s = StringTools.replace(s, '\r', ' ');
    s = StringTools.replace(s, '\t', ' ');
    return s;
}

function cfdAcc() {
    try {
        var a = accuracy;
        if (!(a >= 0)) a = 0;
        a *= 100;
        if (a < 0) a = 0;
        if (a > 100) a = 100;
        return Math.round(a * 10) / 10;
    } catch (e:Dynamic) {}
    return 0;
}

function cfdKeys() {
    var k = 0;
    try {
        var c = PlayState.instance.playerStrums.controls;
        if (c.NOTE_LEFT) k += 1;
        if (c.NOTE_DOWN) k += 2;
        if (c.NOTE_UP) k += 4;
        if (c.NOTE_RIGHT) k += 8;
    } catch (e:Dynamic) {}
    return k;
}

function cfdLoadSession() {
    if (cfdSessionRead) return;
    cfdSessionRead = true;
    var txt = cfdRead(cfdDir + 'cfd_scores/session.json');
    if (txt == null) return;
    try {
        var d = Json.parse(txt);
        cfdSessId = d.id != null ? Std.string(d.id) : '';
        cfdSessMode = d.mode != null ? Std.string(d.mode) : '';
        cfdMulti = d.multi == true;
        cfdAuto = d.autoStart == true;
        cfdOpponent = d.opponentMode == true;
    } catch (e:Dynamic) {}
}

function cfdWriteReady() {
    if (!cfdReadyWritten && cfdSessId != '') {
        cfdReadyWritten = cfdWrite(cfdDir + 'cfd_scores/session_ready.json', '{"id":"' + cfdEsc(cfdSessId) + '","ready":true}');
    }
}

function cfdEnsureOverlay() {
    if (cfdSessMode != 'duel') return;
    try {
        if (cfdSv.exists('cfd_multi_hud')) return;
        cfdSv.set('cfd_multi_hud', true);
        cfdOpp = new FlxText(0, 8, FlxG.width, 'Opponent: 0', 24);
        cfdOpp.alignment = 'left';
        cfdOpp.cameras = [camHUD];
        add(cfdOpp);
        var chars = ['<', 'v', '^', '>'];
        cfdKeyTxt = [];
        for (i in 0...4) {
            var t = new FlxText(8 + i * 40, 40, 0, chars[i], 34);
            t.color = 0xFF666666;
            t.cameras = [camHUD];
            add(t);
            cfdKeyTxt.push(t);
        }
    } catch (e:Dynamic) {}
}

function cfdUpdateOverlay() {
    if (cfdSessMode != 'duel') return;
    var txt = cfdRead(cfdDir + 'cfd_scores/opp.json');
    if (txt == null) return;
    try {
        var d = Json.parse(txt);
        var keys:Int = d.keys != null ? Std.int(d.keys) : 0;
        if (cfdKeyTxt != null) {
            for (i in 0...cfdKeyTxt.length) {
                var bit = 1 << i;
                var on = (keys & bit) != 0;
                cfdKeyTxt[i].color = on ? 0xFFFFFFFF : 0xFF666666;
            }
        }
        if (cfdOpp != null) {
            var nm = d.name != null ? Std.string(d.name) : 'Opponent';
            var sc = d.score != null ? Std.int(d.score) : 0;
            var ms = d.misses != null ? Std.int(d.misses) : 0;
            var acc = d.acc != null ? d.acc : 0;
            cfdOpp.text = nm + ': ' + sc + ' | ' + acc + '% | miss ' + ms;
        }
    } catch (e:Dynamic) {}
}

function create() {
    cfdSv.remove('cfd_score_saved');
    cfdSv.remove('cfd_score_hud');
    cfdSv.remove('cfd_multi_hud');
    cfdLoadSession();
    cfdLog('create ' + PlayState.SONG.meta.name + ' session=' + cfdSessId + ' mode=' + cfdSessMode);
}

function postCreate() {
    cfdLoadSession();
    if (cfdSessMode == 'duel') cfdEnsureOverlay();
}

function onStartCountdown(event) {
    cfdLoadSession();
    if (cfdMulti && cfdAuto && !cfdStarted) {
        cfdHolding = true;
        event.cancelled = true;
        cfdWriteReady();
    }
}

function update(elapsed) {
    cfdLoadSession();
    if (cfdSessMode == 'duel') {
        cfdEnsureOverlay();
    }
    if (cfdHolding && !cfdStarted) {
        cfdWriteReady();
        if (cfdGoTimer < 0) {
            var gt = cfdRead(cfdDir + 'cfd_scores/session_go.json');
            if (gt != null) {
                try {
                    var g = Json.parse(gt);
                    if (g.id == cfdSessId) {
                        cfdGoTimer = g.delay != null ? g.delay : 2.5;
                    }
                } catch (e:Dynamic) {}
            }
        } else {
            cfdGoTimer -= elapsed;
            if (cfdGoTimer <= 0) {
                cfdHolding = false;
                cfdStarted = true;
                try {
                    var inst = PlayState.instance;
                    Reflect.setProperty(inst, '_startCountdownCalled', false);
                    inst.startCountdown();
                } catch (e:Dynamic) {
                    cfdLog('startCountdown after hold error ' + Std.string(e));
                }
            }
        }
    }
    if (cfdSessMode != 'duel' && cfdOpp == null) {
        // обычный мультиплеер без оверлея — просто считаем live
    }
    cfdT -= elapsed;
    if (cfdT > 0) return;
    cfdT = 0.1;
    try {
        var a = cfdAcc();
        if (cfdMulti && cfdSessId != '') {
            File.saveContent(cfdDir + 'cfd_scores/live.json', '{"id":"' + cfdEsc(cfdSessId) + '","score":' + songScore + ',"misses":' + misses + ',"acc":' + a + ',"keys":' + cfdKeys() + '}');
        } else if (cfdOpp != null) {
            File.saveContent(cfdDir + 'cfd_scores/live.json', '{"score":' + songScore + ',"misses":' + misses + ',"acc":' + a + '}');
        }
        if (cfdSessMode == 'duel') cfdUpdateOverlay();
    } catch (e:Dynamic) {}
}

function cfdSave() {
    if (cfdSaved) return;
    cfdSaved = true;
    try {
        cfdLoadSession();
        if (!cfdMatchSaved && cfdSessId != '') {
            var a = cfdAcc();
            File.saveContent(cfdDir + 'cfd_scores/match_result.json', '{"id":"' + cfdEsc(cfdSessId) + '","score":' + Std.int(songScore) + ',"misses":' + Std.int(misses) + ',"acc":' + a + ',"failed":false}');
            cfdMatchSaved = true;
        }
        if (cfdSv.exists('cfd_score_saved')) { cfdLog('already saved'); return; } // второй скрипт уже сохранил
        cfdSv.set('cfd_score_saved', true);
        cfdLog('save ending check charting=' + PlayState.chartingMode + ' valid=' + validScore + ' score=' + songScore + ' misses=' + misses + ' diff=' + PlayState.difficulty + ' fromMods=' + PlayState.fromMods);
        if (PlayState.chartingMode) return; // тест чарта в редакторе не считаем
        if (!validScore) return; // ботплей/чартинг не считаются
        var sc = songScore;
        if (!(sc > 0)) return;
        var folder = '';
        if (PlayState.fromMods) {
            folder = Std.string(ModsFolder.currentModFolder);
            if (folder == 'null') folder = '';
        }
        FileSystem.createDirectory(cfdDir + 'cfd_scores');
        var a = cfdAcc();
        var json = '{"song":"' + cfdEsc(PlayState.SONG.meta.name) + '","diff":"' + cfdEsc(PlayState.difficulty) + '","score":' + Std.int(sc) + ',"misses":' + misses + ',"acc":' + a + ',"folder":"' + cfdEsc(folder) + '"}';
        var stamp = Std.int(Math.random() * 1000000000);
        var rnd = Std.random(1000000000);
        File.saveContent(cfdDir + 'cfd_scores/' + stamp + '_' + rnd + '.json', json);
        cfdLog('written ' + json);
    } catch (e:Dynamic) {
        cfdLog('save error ' + Std.string(e));
    }
}

function destroy() {
    cfdLog('destroy ending=' + endingSong);
    if (endingSong) cfdSave(); // конец песни подтверждён (onSongEnd не отменили)
}
