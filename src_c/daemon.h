/*
 * daemon.h — PID file management, daemonization, signal handling.
 */
#pragma once

#include "roamer.h"

void  daemon_write_pid(void);
void  daemon_remove_pid(void);
pid_t daemon_read_pid(void);
int   daemon_fork(void);          /* returns 0 in child, 1 in parent, -1 on error */
void  daemon_setup_signals(void); /* installs SIGINT/SIGTERM → window_request_quit */
