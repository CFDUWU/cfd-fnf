// CFD-FNF Лаунчер: opponent-mode для обычной игры (Codename Engine).
// При выборе песни в Freeplay принудительно включает режим оппонента.
import sys.io.File;
import sys.FileSystem;
import haxe.Json;

var cfdDir = '__DIR__';
var cfdOpponent = false;

function create() {
    if (FileSystem.exists(cfdDir + 'cfd_scores/session.json')) {
        try {
            var d = Json.parse(File.getContent(cfdDir + 'cfd_scores/session.json'));
            if (d.mode == 'opponent' || d.opponentMode == true) cfdOpponent = true;
        } catch (e:Dynamic) {}
    }
}

function onSelect(event) {
    if (cfdOpponent) {
        event.opponentMode = true;
        event.coopMode = false;
    }
}
