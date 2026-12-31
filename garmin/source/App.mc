import Toybox.Application;
import Toybox.Application.Storage;
import Toybox.Lang;
import Toybox.WatchUi;

class SailingApp extends Application.AppBase {
    private var mRecorder as Recorder = new Recorder();
    private var mHelm as Helm = new Helm();
    private var mData as BoatData = new BoatData();
    private var mTrends as Trends = new Trends();
    private var mPages as Pages?;
    private var mUnits as Units?;
    private var mLink as Link?;
    private var mSampler as Sampler?;

    function initialize() {
        AppBase.initialize();
    }

    // The watch reports to the boat as soon as the app is open (SPEC-0232).
    function onStart(state as Dictionary?) as Void {
        var pages = new Pages(validPages(Storage.getValue("pages")));
        var units = new Units(chosen("feet"), chosen("kilometres"));
        var link = new Link(mData, mTrends, pages);
        // The simulator has no radio, and on a Mac it crashes when asked for one.
        if (!SIMULATED) {
            link.start();
        }
        var sampler = new Sampler(link, mHelm);
        sampler.start();
        mPages = pages;
        mUnits = units;
        mLink = link;
        mSampler = sampler;
    }

    // A choice that was kept; off when none was.
    private function chosen(key as String) as Boolean {
        var kept = Storage.getValue(key);
        return kept instanceof Lang.Boolean && kept;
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
        var pages = mPages as Pages;
        var units = mUnits as Units;
        return [new DataView(mRecorder, mLink as Link, mData, mTrends, pages, units, mHelm),
            new MainDelegate(mRecorder, mHelm, pages, units)];
    }
}
