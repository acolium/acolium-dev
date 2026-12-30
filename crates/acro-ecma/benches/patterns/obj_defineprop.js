(()=>{ let n=0; for(let i=0;i<40000;i++){const o={}; Object.defineProperty(o,'x',{value:i,enumerable:true}); n+=o.x} return n; })()
