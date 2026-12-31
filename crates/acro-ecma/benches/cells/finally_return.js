(()=>{
function f(i){try{return i;}finally{if(i%2)return 0;}}let s=0;for(let i=0;i<20000;i++)s+=f(i);return s;
})()
