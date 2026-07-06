/*
 * daemon.c — PID file management, daemonization, signal handling.
 */
#include "daemon.h"
#include "window.h"

/* ── PID file ──────────────────────────────────────────────────────── */

#define PID_FILE_FMT "%s/.roamer/roamer.pid"

static void pid_path(char *buf, size_t len) {
    const char *home = getenv("HOME");
    snprintf(buf, len, PID_FILE_FMT, home ? home : "/tmp");
}

void daemon_write_pid(void) {
    char path[512];
    pid_path(path, sizeof(path));

    char dir[512];
    const char *home = getenv("HOME");
    snprintf(dir, sizeof(dir), "%s/.roamer", home ? home : "/tmp");
    mkdir(dir, 0755);

    FILE *f = fopen(path, "w");
    if (f) { fprintf(f, "%d\n", getpid()); fclose(f); }
}

void daemon_remove_pid(void) {
    char path[512];
    pid_path(path, sizeof(path));
    unlink(path);
}

pid_t daemon_read_pid(void) {
    char path[512];
    pid_path(path, sizeof(path));
    FILE *f = fopen(path, "r");
    if (!f) return 0;
    pid_t pid = 0;
    if (fscanf(f, "%d", &pid) != 1) pid = 0;
    fclose(f);
    return pid;
}

/* ── daemonize ─────────────────────────────────────────────────────── */

int daemon_fork(void) {
    pid_t pid = fork();
    if (pid < 0) return -1;   /* error */
    if (pid > 0) {
        printf("Roamer started in background (PID %d)\n", pid);
        return 1;             /* parent */
    }
    /* child */
    setsid();
    if (!freopen("/dev/null", "r", stdin))  _exit(1);
    if (!freopen("/dev/null", "w", stdout)) _exit(1);
    if (!freopen("/dev/null", "w", stderr)) _exit(1);
    return 0;                 /* child continues */
}

/* ── signal handling ───────────────────────────────────────────────── */

static void on_signal(int sig) {
    (void)sig;
    window_request_quit();
}

void daemon_setup_signals(void) {
    signal(SIGINT,  on_signal);
    signal(SIGTERM, on_signal);
}
