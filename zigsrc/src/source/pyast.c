// Parse syntax only. Neither the component nor its imports are executed.
// Keep roots alive for one lowering pass. AST fields and list entries are
// borrowed from these roots, so no PyObject escapes into the Zig parse cache.
#define PY_SSIZE_T_CLEAN
#include <Python.h>
#include <pthread.h>
static pthread_once_t once = PTHREAD_ONCE_INIT;
static _Thread_local PyObject *roots;
static _Thread_local PyGILState_STATE previous;
static void init_parser(void) {
    if (Py_IsInitialized()) return;
    PyConfig config;
    PyConfig_InitIsolatedConfig(&config);
    config.site_import = 0;
    config.write_bytecode = 0;
    config.install_signal_handlers = 0;
    PyStatus status = Py_InitializeFromConfig(&config);
    PyConfig_Clear(&config);
    if (!PyStatus_Exception(status)) PyEval_SaveThread();
}
int zv_ast_begin(void) {
    pthread_once(&once, init_parser);
    if (!Py_IsInitialized()) return 0;
    previous = PyGILState_Ensure();
    roots = PyList_New(0);
    if (roots) return 1;
    PyGILState_Release(previous);
    return 0;
}
void zv_ast_end(void) {
    Py_CLEAR(roots);
    PyErr_Clear();
    PyGILState_Release(previous);
}
PyObject *zv_parse(const char *source, int expression, int quiet) {
    PyCompilerFlags flags = {.cf_flags = PyCF_ONLY_AST, .cf_feature_version = PY_MINOR_VERSION};
    PyObject *root = Py_CompileStringExFlags(source, "<zvelte>", expression ? Py_eval_input : Py_file_input, &flags, 0);
    // Template expressions are consumed synchronously. Keep only module
    // trees in roots, since their symbols live across both compiler passes.
    if (quiet) {
        if (!root) PyErr_Clear();
        return root;
    }
    if (!root || PyList_Append(roots,root) < 0) {
        Py_XDECREF(root);
        PyErr_Print();
        return NULL;
    }
    Py_DECREF(root);
    return root;
}
void zv_release_template(PyObject *root) { Py_DECREF(root); }
PyObject *zv_field(PyObject *o,const char *key) {
    if (o == Py_None) return o;
    PyObject *d = PyObject_GetAttrString(o,"__dict__");
    if (!d) { PyErr_Clear(); return Py_None; }
    PyObject *v = PyDict_GetItemString(d,key);
    Py_DECREF(d);
    return v ? v : Py_None;
}
const char *zv_kind(PyObject *o) { return Py_TYPE(o)->tp_name; }
const char *zv_text(PyObject *o, size_t *len) {
    Py_ssize_t n=0;
    const char *p = PyUnicode_Check(o) ? PyUnicode_AsUTF8AndSize(o,&n) : NULL;
    *len=n;
    if (!p) PyErr_Clear();
    return p;
}
long long zv_integer(PyObject *o) {
    if (!PyLong_Check(o)) return 0;
    long long x=PyLong_AsLongLong(o);
    if (PyErr_Occurred()) {PyErr_Clear();return LLONG_MAX;}
    return x;
}
double zv_float(PyObject *o) { return PyFloat_AsDouble(o); }
PyObject **zv_list(PyObject *o,size_t *n) {
    *n = PyList_Check(o) ? PyList_GET_SIZE(o) : 0;
    return *n ? PySequence_Fast_ITEMS(o) : NULL;
}
