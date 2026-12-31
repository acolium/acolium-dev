(()=>{
let s=0; for(let i=0;i<2000;i++)s+=new Function("return "+i)();return s;
})()
