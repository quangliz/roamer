/*
 * main.c — Entry point and CLI argument handling.
 */
#include "roamer.h"
#include "window.h"
#include "daemon.h"

int main(int argc, char **argv) {
    int daemon_mode = 0;

    for (int i = 1; i < argc; i++) {
        if (strcmp(argv[i], "--daemon") == 0 || strcmp(argv[i], "-d") == 0) {
            daemon_mode = 1;
        } else if (strcmp(argv[i], "--stop") == 0 || strcmp(argv[i], "-s") == 0) {
            pid_t pid = daemon_read_pid();
            if (pid > 0) {
                if (kill(pid, SIGTERM) == 0) {
                    printf("Stopped roamer (PID %d)\n", pid);
                    daemon_remove_pid();
                } else {
                    perror("kill");
                    daemon_remove_pid();  /* stale PID file */
                }
            } else {
                fprintf(stderr, "No roamer running (no PID file)\n");
            }
            return 0;
        } else if (strcmp(argv[i], "--help") == 0 || strcmp(argv[i], "-h") == 0) {
            printf("Usage: roamer [OPTIONS]\n"
                   "  --daemon, -d   Fork to background\n"
                   "  --stop,   -s   Stop a running daemon\n"
                   "  --help,   -h   Show this help\n");
            return 0;
        }
    }

    /* daemonize if requested */
    if (daemon_mode) {
        int ret = daemon_fork();
        if (ret != 0) return (ret < 0) ? 1 : 0;  /* parent or error exits */
    }

    srand((unsigned)time(NULL) ^ (unsigned)getpid());

    daemon_setup_signals();
    daemon_write_pid();

    /* init window */
    RoamerWindow win;
    if (window_init(&win) < 0) {
        daemon_remove_pid();
        return 1;
    }

    /* init roamer */
    Roamer roamer;
    roamer_init(&roamer, win.screen_height - CHAR_H - 4);

    /* run */
    window_run(&win, &roamer);

    /* cleanup */
    window_cleanup(&win);
    daemon_remove_pid();

    return 0;
}
