import Toybox.Lang;

// Minutes and seconds, as "3:07".
function formatElapsed(seconds as Number) as String {
    return (seconds / 60).format("%d") + ":" + (seconds % 60).format("%02d");
}
