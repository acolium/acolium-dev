function f(...r){return r.length+r[0];}function g(){return arguments.length;}function run(){let s=0;for(let i=0;i<60000;i++)s+=f(i,1,2)+g(1,2,3);return s;}run()
