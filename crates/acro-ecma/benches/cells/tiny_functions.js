function add(a,b){return a+b;}const o={m(){return add(1,2);}};[1,2,3].map(x=>o.m()+x).join()
