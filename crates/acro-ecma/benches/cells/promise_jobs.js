let s=0;async function f(i){await null;s+=i;}for(let i=0;i<20000;i++)f(i);0
