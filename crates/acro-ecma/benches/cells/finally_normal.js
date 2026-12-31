(()=>{
let s=0;for(let i=0;i<100000;i++){try{s+=i&1;}finally{s++;}}return s;
})()
