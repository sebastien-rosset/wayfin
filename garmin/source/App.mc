import Toybox.Application;
import Toybox.Lang;
import Toybox.WatchUi;

class SailingApp extends Application.AppBase {
    private var mRecorder as Recorder = new Recorder();
    private var mLink as Link = new Link();
    private var mSampler as Sampler?;

    function initialize() {
        AppBase.initialize();
    }

    // The watch reports to the boat as soon as the app is open (SPEC-0232).
    function onStart(state as Dictionary?) as Void {
        // The simulator has no radio, and on a Mac it crashes when asked for one.
        if (!SIMULATED) {
            mLink.start();
        }
        var sampler = new Sampler(mLink);
        sampler.start();
        mSampler = sampler;
    }

    // Leaving the app must not lose a recording.
    function onStop(state as Dictionary?) as Void {
        var sampler = mSampler;
        if (sampler != null) {
            sampler.stop();
        }
        mRecorder.save();
    }

    function getInitialView() {
        return [new MainView(mRecorder, mLink), new MainDelegate(mRecorder)];
    }
}
