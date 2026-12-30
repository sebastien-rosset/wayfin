import Toybox.Lang;
import Toybox.System;
import Toybox.WatchUi;

// Only the START button does anything. Stopping takes two presses, because a bent wrist at a
// wheel or a winch can push a button by itself.
class MainDelegate extends WatchUi.BehaviorDelegate {
    private var mRecorder as Recorder;
    private var mStop as TwoPresses = new TwoPresses(3000);

    function initialize(recorder as Recorder) {
        BehaviorDelegate.initialize();
        mRecorder = recorder;
    }

    function onKey(event as WatchUi.KeyEvent) as Boolean {
        if (event.getKey() != WatchUi.KEY_ENTER) {
            return false;
        }
        if (!mRecorder.hasRecording()) {
            mRecorder.start();
        } else if (mStop.press(System.getTimer())) {
            mRecorder.save();
        }
        WatchUi.requestUpdate();
        return true;
    }

    // BACK does not leave the app while it records.
    function onBack() as Boolean {
        return mRecorder.isRecording();
    }

    // A wet sleeve is not a press.
    function onTap(event as WatchUi.ClickEvent) as Boolean {
        return true;
    }
}
