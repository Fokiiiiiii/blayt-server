package sh.foki.blayt;

final class ProgressSteps {
    static final int OFF = 0;
    static final int BOOT = 1;
    static final int UP = 2;
    static final int BAD = 3;

    private ProgressSteps() { }

    static int overall(int server, int vpn) {
        if (server == BAD || vpn == BAD) return BAD;
        if (server == UP && vpn == UP) return UP;
        if (server != OFF || vpn != OFF) return BOOT;
        return OFF;
    }
}
