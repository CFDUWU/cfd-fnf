// CFD-MULTI TITLE: авто-запуск выбранной песни в мультиплеере (Nightmare Vision / VS Impostor Legacy).
import sys.io.File;
import sys.FileSystem;
import haxe.Json;
import funkin.states.FreeplayState;

var cfdDir = '__DIR__';
var cfdT = 0.0;
var cfdDone = false;

function onUpdate(elapsed) {
    if (cfdDone) return;
    cfdT += elapsed;
    if (cfdT < 1.0) return;
    cfdDone = true;
    try {
        if (!FileSystem.exists(cfdDir + 'cfd_scores/session.json')) return;
        var d = Json.parse(File.getContent(cfdDir + 'cfd_scores/session.json'));
        if (d.autoStart != true) return;
        var song:String = Std.string(d.songDisplay);
        FreeplayState.loadSong(song, false);
    } catch (e:Dynamic) {
        trace('[CFD] autostart error: ' + Std.string(e));
    }
}
