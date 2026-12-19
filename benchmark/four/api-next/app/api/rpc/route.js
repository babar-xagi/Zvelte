export async function POST(req){
 const {method,params}=await req.json();
 if(method!=="total")return Response.json({error:"unknown method"},{status:400});
 return Response.json({result:params[0].reduce((a,b)=>a+b,0)});
}
