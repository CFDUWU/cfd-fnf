// CFD-FNF Лаунчер: авто-запуск выбранной песни в мультиплеере (Codename Engine).
import sys.io.File;
import sys.FileSystem;
import haxe.Json;
import flixel.FlxG;
import funkin.game.PlayState;

var cfdDir = '__DIR__';
var cfdChecked = false;
var cfdStarted = false;
var cfdT = 0.0;

function cfdTryStart() {
    if (cfdStarted) return;
    if (FileSystem.exists(cfdDir + 'cfd_scores/session.json')) {
        try {
            var d = Json.parse(File.getContent(cfdDir + 'cfd_scores/session.json'));
            if (d.autoStart != true) {
                cfdStarted = true;
                return;
            }
            var song:String = Std.string(d.songKey);
            var diff:String = d.diff != null ? Std.string(d.diff) : 'normal';
            var opp:Bool = d.opponentMode == true;
            cfdStarted = true;
            PlayState.loadSong(song, diff, null, opp, false);
            FlxG.switchState(new PlayState());
        } catch (e:Dynamic) {
            trace('[CFD] autostart error: ' + Std.string(e));
            cfdStarted = true;
        }
    }
}

function update(elapsed) {
    if (cfdStarted) return;
    cfdT -= elapsed;
    if (cfdT > 0) return;
    cfdT = 0.15;
    cfdTryStart();
}
