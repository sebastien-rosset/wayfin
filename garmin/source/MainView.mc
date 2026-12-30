import Toybox.Graphics;
import Toybox.Lang;
import Toybox.Timer;
import Toybox.WatchUi;

class MainView extends WatchUi.View {
    private var mRecorder as Recorder;
    private var mTimer as Timer.Timer = new Timer.Timer();

    function initialize(recorder as Recorder) {
        View.initialize();
        mRecorder = recorder;
    }

    function onShow() as Void {
        mTimer.start(method(:tick), 1000, true);
    }

    function onHide() as Void {
        mTimer.stop();
    }

    function tick() as Void {
        WatchUi.requestUpdate();
    }

    function onUpdate(dc as Graphics.Dc) as Void {
        dc.setColor(Graphics.COLOR_WHITE, Graphics.COLOR_BLACK);
        dc.clear();
        var text = statusText(mRecorder.hasRecording(), mRecorder.isRecording(),
            mRecorder.hasFailed(), mRecorder.seconds());
        dc.drawText(dc.getWidth() / 2, dc.getHeight() / 2, Graphics.FONT_MEDIUM, text,
            Graphics.TEXT_JUSTIFY_CENTER | Graphics.TEXT_JUSTIFY_VCENTER);
    }
}
