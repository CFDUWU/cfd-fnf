// CFD-MULTI: мультиплеер, дуэль (оверлей нажатий соперника) и результаты (Nightmare Vision).
import sys.io.File;
import sys.FileSystem;
import haxe.Json;
import funkin.input.Controls;

var cfdDir = '__DIR__';
var cfdSessId = '';
var cfdSessMode = '';
var cfdMulti = false;
var cfdAuto = false;
var cfdOpponent = false;
var cfdOppSetup = false;
var cfdRead = false;
var cfdHolding = false;
var cfdStarted = false;
var cfdGoTimer = -1;
var cfdReadyWritten = false;
var cfdLiveT = 0.0;
var cfdOppTxt = null;
var cfdKeys = [];
var cfdMatchSaved = false;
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
    try { File.saveContent(cfdDir + 'cfd_scores/cfd_multi_dbg.txt', Std.string(msg) + '\n'); } catch (e:Dynamic) {}
}

function cfdLoadSession() {
    if (cfdRead) return;
    cfdRead = true;
    try {
        if (!FileSystem.exists(cfdDir + 'cfd_scores/session.json')) return;
        var d = Json.parse(File.getContent(cfdDir + 'cfd_scores/session.json'));
        cfdSessId = d.id != null ? Std.string(d.id) : '';
        cfdSessMode = d.mode != null ? Std.string(d.mode) : '';
        cfdMulti = d.multi == true;
        cfdAuto = d.autoStart == true;
        cfdOpponent = d.opponentMode == true || cfdSessMode == 'opponent' || (d.role != null && Std.string(d.role) == 'opp');
    } catch (e:Dynamic) {}
}

// opponent-mode: просто меняем местами управление левой и правой сторон.
// Поля/чарты и персонажи остаются на своих местах (как в Codename Engine).
function cfdSetupOpponent() {
    if (!cfdOpponent || cfdOppSetup) return;
    try {
        var ps = PlayState.instance.playerStrums;
        var os = PlayState.instance.opponentStrums;
        if (ps == null || os == null) return;
        cfdOppSetup = true;
        var hit = ps.noteHitCallback;
        ps.noteHitCallback = os.noteHitCallback;
        os.noteHitCallback = hit;
        var miss = ps.noteMissCallback;
        ps.noteMissCallback = os.noteMissCallback;
        os.noteMissCallback = miss;
        ps.playerControls = false;
        ps.autoPlayed = true;
        os.playerControls = true;
        os.autoPlayed = false;
        cfdLog('opponent mode: controls swapped');
    } catch (e:Dynamic) { cfdLog('opponent error ' + Std.string(e)); }
}

function noteMissPress(direction) {
    if (!cfdOppSetup) return;
    try {
        var dirs = ['singLEFT', 'singDOWN', 'singUP', 'singRIGHT'];
        var idx:Int = Std.int(Math.abs(direction)) % 4;
        var missAnim = dirs[idx] + 'miss';
        var bf = PlayState.instance.boyfriend;
        var dad = PlayState.instance.dad;
        if (bf != null && bf.getAnimName() == missAnim) bf.dance();
        if (dad != null) dad.playAnim(missAnim, true);
    } catch (e:Dynamic) {}
}

function cfdEnsureOverlay() {
    if (cfdSessMode != 'duel' || cfdOppTxt != null) return;
    try {
        cfdOppTxt = new FlxText(8, 8, 640, 'Opponent: 0', 24);
        cfdOppTxt.cameras = [PlayState.instance.camHUD];
        PlayState.instance.add(cfdOppTxt);
        var chars = ['<', 'v', '^', '>'];
        for (i in 0...4) {
            var t = new FlxText(8 + i * 40, 42, 0, chars[i], 34);
            t.color = 0xFF666666;
            t.cameras = [PlayState.instance.camHUD];
            PlayState.instance.add(t);
            cfdKeys.push(t);
        }
    } catch (e:Dynamic) { cfdLog('overlay err ' + Std.string(e)); }
}

function cfdUpdateOverlay() {
    if (cfdSessMode != 'duel') return;
    try {
        if (!FileSystem.exists(cfdDir + 'cfd_scores/opp.json')) return;
        var d = Json.parse(File.getContent(cfdDir + 'cfd_scores/opp.json'));
        var keys:Int = d.keys != null ? Std.int(d.keys) : 0;
        for (i in 0...cfdKeys.length) {
            var bit = 1 << i;
            cfdKeys[i].color = ((keys & bit) != 0) ? 0xFFFFFFFF : 0xFF666666;
        }
        if (cfdOppTxt != null) {
            var nm = d.name != null ? Std.string(d.name) : 'Opponent';
            var sc = d.score != null ? Std.int(d.score) : 0;
            var ms = d.misses != null ? Std.int(d.misses) : 0;
            var acc = d.acc != null ? d.acc : 0;
            cfdOppTxt.text = nm + ': ' + sc + ' | ' + acc + '% | miss ' + ms;
        }
    } catch (e:Dynamic) {}
}

function cfdWriteReady() {
    if (cfdReadyWritten || cfdSessId == '') return;
    try {
        File.saveContent(cfdDir + 'cfd_scores/session_ready.json', '{"id":"' + cfdSessId + '","ready":true}');
        cfdReadyWritten = true;
    } catch (e:Dynamic) {}
}

function cfdGetKeys() {
    var k = 0;
    try {
        var c = Controls.instance;
        if (c.NOTE_LEFT) k += 1;
        if (c.NOTE_DOWN) k += 2;
        if (c.NOTE_UP) k += 4;
        if (c.NOTE_RIGHT) k += 8;
    } catch (e:Dynamic) {}
    return k;
}

function cfdAcc() {
    var a = PlayState.instance.ratingPercent * 100.0;
    if (!(a >= 0)) a = 0;
    if (a > 100) a = 100;
    return Math.round(a * 10) / 10;
}

function cfdWriteResult() {
    if (cfdMatchSaved || cfdSessId == '') return;
    try {
        var sc = Std.int(PlayState.instance.songScore);
        if (sc < 0) sc = 0;
        var ms = Std.int(PlayState.instance.songMisses);
        var a = cfdAcc();
        File.saveContent(cfdDir + 'cfd_scores/match_result.json', '{"id":"' + cfdSessId + '","score":' + sc + ',"misses":' + ms + ',"acc":' + a + ',"failed":false}');
        cfdMatchSaved = true;
    } catch (e:Dynamic) {}
}

function onCreatePost() {
    cfdLoadSession();
    cfdSetupOpponent();
    if (cfdSessMode == 'duel') cfdEnsureOverlay();
}

function onStartCountdown() {
    cfdLoadSession();
    if (cfdMulti && cfdAuto && !cfdStarted) {
        cfdHolding = true;
        cfdWriteReady();
        return Function_Stop;
    }
    return Function_Continue;
}

function onUpdate(elapsed) {
    cfdLoadSession();
    cfdSetupOpponent();
    if (cfdSessMode == 'duel') cfdEnsureOverlay();
    var dt = elapsed != null ? elapsed : 0.0;
    if (cfdHolding && !cfdStarted) {
        cfdWriteReady();
        if (cfdGoTimer < 0) {
            try {
                if (FileSystem.exists(cfdDir + 'cfd_scores/session_go.json')) {
                    var g = Json.parse(File.getContent(cfdDir + 'cfd_scores/session_go.json'));
                    if (g.id == cfdSessId) {
                        cfdGoTimer = g.delay != null ? g.delay : 2.5;
                        cfdLog('go timer ' + cfdGoTimer);
                    }
                }
            } catch (e:Dynamic) {}
        } else {
            cfdGoTimer -= dt;
            if (cfdGoTimer <= 0) {
                cfdHolding = false;
                cfdStarted = true;
                try {
                    PlayState.instance.startCountdown();
                    cfdLog('startCountdown called');
                } catch (e:Dynamic) { cfdLog('start err ' + Std.string(e)); }
            }
        }
    }
    cfdLiveT -= dt;
    if (cfdLiveT > 0) return;
    cfdLiveT = 0.1;
    try {
        var sc = Std.int(PlayState.instance.songScore);
        if (sc < 0) sc = 0;
        var ms = Std.int(PlayState.instance.songMisses);
        if (cfdMulti && cfdSessId != '') {
            File.saveContent(cfdDir + 'cfd_scores/live.json', '{"id":"' + cfdSessId + '","score":' + sc + ',"misses":' + ms + ',"acc":' + cfdAcc() + ',"keys":' + cfdGetKeys() + '}');
        }
        if (cfdSessMode == 'duel') cfdUpdateOverlay();
    } catch (e:Dynamic) {}
}

function onEndSong() {
    cfdLoadSession();
    cfdWriteResult();
    return Function_Continue;
}

function onDestroy() {
    cfdLoadSession();
    cfdWriteResult();
}
