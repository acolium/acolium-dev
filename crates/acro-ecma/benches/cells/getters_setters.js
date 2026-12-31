const o={v:0,get x(){return this.v;},set x(n){this.v=n;}};function run(){for(let i=0;i<150000;i++)o.x=o.x+1;return o.x;}run()
