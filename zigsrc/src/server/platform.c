// Narrow Linux/OpenSSL boundary. Scheduling, protocol and policy live in Zig.
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <netinet/tcp.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <pthread.h>
#include <signal.h>
#include <spawn.h>
#include <sys/wait.h>
#include <unistd.h>
#include <openssl/ssl.h>
#include <openssl/err.h>
#include <openssl/rand.h>

static volatile sig_atomic_t stop;
static void on_signal(int sig) { (void)sig; stop = 1; }
int zv_stop(void) { return stop; }
int64_t zv_now(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (int64_t)ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
}
static pthread_mutex_t guard = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t change = PTHREAD_COND_INITIALIZER;
void zv_lock(void) { pthread_mutex_lock(&guard); }
void zv_unlock(void) { pthread_mutex_unlock(&guard); }
void zv_notify(void) { pthread_cond_broadcast(&change); }
void zv_wait(int64_t until) {
    struct timespec ts = {until/1000, (until%1000)*1000000};
    pthread_cond_clockwait(&change, &guard, CLOCK_MONOTONIC, &ts);
}
int zv_listen(const char *ip, uint16_t *port, int restricted) {
    struct sockaddr_storage storage = {0};
    struct sockaddr_in *a = (void *)&storage;
    struct sockaddr_in6 *b = (void *)&storage;
    socklen_t size;
    if (inet_pton(AF_INET, ip, &a->sin_addr) == 1) {
        if (restricted && (ntohl(a->sin_addr.s_addr)>>24)!=127) return -1;
        a->sin_family=AF_INET; a->sin_port=htons(*port); size=sizeof(*a);
    } else if (inet_pton(AF_INET6, ip, &b->sin6_addr) == 1) {
        if (restricted && !IN6_IS_ADDR_LOOPBACK(&b->sin6_addr)) return -1;
        b->sin6_family=AF_INET6; b->sin6_port=htons(*port); size=sizeof(*b);
    } else return -1;
    int fd=socket(storage.ss_family,SOCK_STREAM|SOCK_CLOEXEC|SOCK_NONBLOCK,0);
    if (fd<0) return -1;
    int yes=1;
    setsockopt(fd,SOL_SOCKET,SO_REUSEADDR,&yes,sizeof(yes));
    if (bind(fd,(void*)&storage,size) || listen(fd,256) || getsockname(fd,(void*)&storage,&size)) {
        close(fd); return -1;
    }
    *port=ntohs(storage.ss_family==AF_INET ? a->sin_port : b->sin6_port);
    signal(SIGPIPE,SIG_IGN);
    signal(SIGINT,on_signal);
    signal(SIGTERM,on_signal);
    return fd;
}
int zv_accept(int listener, unsigned char *peer) {
    struct pollfd p={listener,POLLIN,0};
    if(poll(&p,1,100)<=0) return -1;
    struct sockaddr_storage addr;
    socklen_t len=sizeof(addr);
    int fd=accept4(listener,(void*)&addr,&len,SOCK_CLOEXEC|SOCK_NONBLOCK);
    if(fd<0) return -1;
    int yes=1;
    setsockopt(fd,IPPROTO_TCP,TCP_NODELAY,&yes,sizeof(yes));
    memset(peer,0,16);
    if(addr.ss_family==AF_INET) {
        peer[10]=peer[11]=255;
        memcpy(peer+12,&((struct sockaddr_in*)&addr)->sin_addr,4);
    } else memcpy(peer,&((struct sockaddr_in6*)&addr)->sin6_addr,16);
    return fd;
}
int zv_ip(const char *ip) {
    struct in6_addr tmp;
    return inet_pton(AF_INET,ip,&tmp)==1 || inet_pton(AF_INET6,ip,&tmp)==1;
}
SSL_CTX *zv_tls(const char *cert, const char *key) {
    SSL_CTX *ctx=SSL_CTX_new(TLS_server_method());
    if(!ctx) return NULL;
    SSL_CTX_set_options(ctx,SSL_OP_NO_COMPRESSION|SSL_OP_NO_RENEGOTIATION);
    if (SSL_CTX_set_min_proto_version(ctx,TLS1_2_VERSION)!=1 ||
        SSL_CTX_use_certificate_chain_file(ctx,cert)!=1 ||
        SSL_CTX_use_PrivateKey_file(ctx,key,SSL_FILETYPE_PEM)!=1 ||
        SSL_CTX_check_private_key(ctx)!=1) { SSL_CTX_free(ctx); return NULL; }
    return ctx;
}
static int wait_fd(int fd,int writing,int64_t end) {
    struct pollfd p={fd,writing?POLLOUT:POLLIN,0};
    for (;;) {
        int64_t left=end-zv_now();
        if(left<=0) return -2;
        int rc=poll(&p,1,(int)left);
        if (rc>=0) return rc ? 1 : -2;
        if(errno!=EINTR) return -1;
    }
}
static int retry_ssl(SSL *ssl,int fd,int rc,int64_t end) {
    int e=SSL_get_error(ssl,rc);
    if(e!=SSL_ERROR_WANT_READ && e!=SSL_ERROR_WANT_WRITE) return -1;
    return wait_fd(fd,e==SSL_ERROR_WANT_WRITE,end);
}
SSL *zv_handshake(SSL_CTX *ctx,int fd) {
    SSL *ssl=SSL_new(ctx);
    if(!ssl) return NULL;
    if(SSL_set_fd(ssl,fd)!=1) { SSL_free(ssl); return NULL; }
    int64_t end=zv_now()+5000;
    for (;;) {
        ERR_clear_error();
        int rc=SSL_accept(ssl);
        if(rc==1) return ssl;
        if(retry_ssl(ssl,fd,rc,end)<0) { SSL_free(ssl); return NULL; }
    }
}
int zv_io(SSL *ssl,int fd,int writing,void *data,int len,int64_t end) {
    for (;;) {
        if(zv_now()>=end) return -2;
        int rc;
        if(ssl) {
            ERR_clear_error();
            rc=writing?SSL_write(ssl,data,len):SSL_read(ssl,data,len);
            if(rc>0) return rc;
            rc=retry_ssl(ssl,fd,rc,end);
        } else {
            rc=writing?send(fd,data,len,MSG_NOSIGNAL):recv(fd,data,len,0);
            if(rc>=0) return rc;
            if(errno==EINTR) continue;
            if(errno!=EAGAIN && errno!=EWOULDBLOCK) return -1;
            rc=wait_fd(fd,writing,end);
        }
        if(rc<0) return rc;
    }
}
void zv_close(SSL *ssl, int fd) {
    if(ssl) { SSL_shutdown(ssl); SSL_free(ssl); }
    close(fd);
}
// socketpair keeps the worker protocol separate from diagnostic stderr.
int zv_worker(char *const argv[],const char *cwd,int *pid) {
    int pair[2];
    if(socketpair(AF_UNIX,SOCK_STREAM|SOCK_CLOEXEC,0,pair)) return -1;
    posix_spawn_file_actions_t actions;
    if(posix_spawn_file_actions_init(&actions)) goto fail;
    int rc=posix_spawn_file_actions_addchdir_np(&actions,cwd) ||
        posix_spawn_file_actions_adddup2(&actions,pair[1],0) ||
        posix_spawn_file_actions_adddup2(&actions,pair[1],1) ||
        fcntl(pair[0],F_SETFL,O_NONBLOCK)<0 ||
        posix_spawnp(pid,argv[0],&actions,NULL,argv,environ);
    posix_spawn_file_actions_destroy(&actions);
    if(!rc) { close(pair[1]); return pair[0]; }
fail:
    close(pair[0]); close(pair[1]); return -1;
}
void zv_reap(int pid) {
    if(pid<=0) return;
    kill(pid,SIGKILL);
    while(waitpid(pid,NULL,0)<0 && errno==EINTR) {}
}
