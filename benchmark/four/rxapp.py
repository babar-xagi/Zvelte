import reflex as rx
from reflex.vars.sequence import ArrayVar
from starlette.applications import Starlette
from starlette.responses import JSONResponse
from starlette.routing import Route

async def total(request):
    data = await request.json()
    if data["method"] != "total":
        return JSONResponse({"error":"unknown method"},status_code=400)
    return JSONResponse({"result":sum(data["params"][0])})

def index():
    count = rx.client_state(0)
    rows = rx.client_state(ArrayVar.range(0))
    return rx.el.main(
        rx.el.h1("List Lab"),
        rx.el.button("Increment",id="inc",on_click=count.set(count.value+1)),
        rx.el.output(count.value,id="value"),
        rx.el.button("Create",id="make",on_click=rows.set(ArrayVar.range(1000))),
        rx.el.button("Reverse",id="reverse",on_click=rows.set(rows.value.reverse())),
        rx.el.button("Append",id="append",on_click=rows.set(rows.value + rx.Var.create([rows.value.length()]))),
        rx.el.button("Clear",id="clear",on_click=rows.set(ArrayVar.range(0))),
        rx.el.div(rx.foreach(rows.value,lambda row: rx.el.div("Row ",row,class_name="entry",key=row,height="20px")),id="list"),
        font="16px/20px Arial,sans-serif",width="680px",margin="20px",
    )

app = rx.App(api_transformer=Starlette(routes=[Route("/api/rpc",total,methods=["POST"])]))
app.add_page(index,title="List Lab")
