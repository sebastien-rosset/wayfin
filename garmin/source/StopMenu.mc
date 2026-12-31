import Toybox.Lang;
import Toybox.WatchUi;

enum {
    PRESS_STARTS,
    PRESS_STOPS,
    PRESS_ASKS
}

// What a press of START does, as on Garmin's own activities (SPEC-0236).
function pressDoes(hasRecording as Boolean, isRecording as Boolean) as Number {
    if (!hasRecording) {
        return PRESS_STARTS;
    }
    return isRecording ? PRESS_STOPS : PRESS_ASKS;
}

// What to do with a stopped recording. Resume is first, so a second stray press undoes the first.
function askWhatToDo(recorder as Recorder) as Void {
    var menu = new WatchUi.Menu2({:title => "Stopped"});
    menu.addItem(new WatchUi.MenuItem("Resume", null, :resume, null));
    menu.addItem(new WatchUi.MenuItem("Save", null, :save, null));
    menu.addItem(new WatchUi.MenuItem("Discard", null, :discard, null));
    WatchUi.pushView(menu, new StopMenuDelegate(recorder), WatchUi.SLIDE_IMMEDIATE);
}

class StopMenuDelegate extends WatchUi.Menu2InputDelegate {
    private var mRecorder as Recorder;

    function initialize(recorder as Recorder) {
        Menu2InputDelegate.initialize();
        mRecorder = recorder;
    }

    function onSelect(item as WatchUi.MenuItem) as Void {
        var id = item.getId();
        if (id == :discard) {
            WatchUi.pushView(new WatchUi.Confirmation("Discard?"), new DiscardDelegate(mRecorder),
                WatchUi.SLIDE_IMMEDIATE);
            return;
        }
        if (id == :resume) {
            mRecorder.resume();
        } else {
            mRecorder.save();
        }
        WatchUi.popView(WatchUi.SLIDE_IMMEDIATE);
    }
}

// The answer to the second question. The watch closes the question itself; the menu under it stays
// when the answer is no.
class DiscardDelegate extends WatchUi.ConfirmationDelegate {
    private var mRecorder as Recorder;

    function initialize(recorder as Recorder) {
        ConfirmationDelegate.initialize();
        mRecorder = recorder;
    }

    function onResponse(response as WatchUi.Confirm) as Boolean {
        if (response == WatchUi.CONFIRM_YES) {
            mRecorder.discard();
            WatchUi.popView(WatchUi.SLIDE_IMMEDIATE);
        }
        return true;
    }
}
