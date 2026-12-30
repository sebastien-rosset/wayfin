import Toybox.Application;
import Toybox.Lang;
import Toybox.WatchUi;

class SailingApp extends Application.AppBase {
    private var mRecorder as Recorder = new Recorder();

    function initialize() {
        AppBase.initialize();
    }

    // Leaving the app must not lose a recording.
    function onStop(state as Dictionary?) as Void {
        mRecorder.save();
    }

    function getInitialView() {
        return [new MainView(mRecorder), new MainDelegate(mRecorder)];
    }
}
