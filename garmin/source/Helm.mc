import Toybox.Attention;
import Toybox.Lang;

enum {
    HELM_NOT_SAID,
    HELM_AT,
    HELM_OFF
}

// What the wearer has said of the helm (SPEC-0236). Not said each time the app is opened.
class Helm {
    var state as Number = HELM_NOT_SAID;

    function initialize() {
    }

    function change() as Void {
        state = state == HELM_AT ? HELM_OFF : HELM_AT;
        buzz(buzzes(state));
    }

    private function buzz(times as Number) as Void {
        if (!(Attention has :vibrate)) {
            return;
        }
        var pattern = [new Attention.VibeProfile(100, 300)] as Array<Attention.VibeProfile>;
        if (times == 2) {
            pattern.add(new Attention.VibeProfile(0, 200));
            pattern.add(new Attention.VibeProfile(100, 300));
        }
        Attention.vibrate(pattern);
    }
}

function buzzes(state as Number) as Number {
    return state == HELM_OFF ? 2 : 1;
}

function helmText(state as Number) as String {
    return state == HELM_AT ? "At helm" : (state == HELM_OFF ? "Off helm" : "");
}

// The line at the top of a page: the helm mark, and the link when it is not connected.
function topLine(state as Number, link as String) as String {
    var helm = helmText(state);
    if (link.equals("connected")) {
        return helm;
    }
    return helm.length() == 0 ? link : helm + ", " + link;
}
