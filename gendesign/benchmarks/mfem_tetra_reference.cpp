// Independent isotropic reference on identical explicit mesh/loads/restraints.
// External benchmark only; MFEM is not linked into the Rust application.
#include "mfem.hpp"
#include <fstream>
#include <iomanip>
#include <iostream>
#include <vector>
struct C {int node,axis;double value;};
struct F {int node;double value[3];};
int main(int argc,char**argv){
    if(argc!=3)return 2;std::ifstream in(argv[1]);int nv,ne,nc,nf;if(!(in>>nv>>ne>>nc>>nf)||nv<4||ne<1||nc<0||nf<0)return 2;
    mfem::Mesh mesh(3,nv,ne);for(int i=0;i<nv;i++){double x,y,z;in>>x>>y>>z;mesh.AddVertex(x,y,z);}for(int i=0;i<ne;i++){int a,b,c,d;in>>a>>b>>c>>d;mesh.AddTet(a,b,c,d,1);}mesh.FinalizeTopology();mesh.Finalize(true,true);
    std::vector<C> cs(nc);for(auto &c:cs)in>>c.node>>c.axis>>c.value;std::vector<F> fs(nf);for(auto &f:fs)in>>f.node>>f.value[0]>>f.value[1]>>f.value[2];if(!in)return 2;
    mfem::H1_FECollection fec(1,3);mfem::FiniteElementSpace space(&mesh,&fec,3);mfem::Array<int> essential,vdofs;
    mfem::GridFunction u(&space);u=0.0;for(const auto &c:cs){space.GetVertexVDofs(c.node,vdofs);if(vdofs.Size()!=3||c.axis<0||c.axis>2)return 2;essential.Append(vdofs[c.axis]);u[vdofs[c.axis]]=c.value;}essential.Sort();essential.Unique();
    mfem::LinearForm load(&space);load=0.0;for(const auto &f:fs){space.GetVertexVDofs(f.node,vdofs);for(int i=0;i<3;i++)load[vdofs[i]]+=f.value[i];}
    constexpr double e=3e9,nu=0.3;mfem::ConstantCoefficient lambda(e*nu/((1+nu)*(1-2*nu))),mu(e/(2*(1+nu)));mfem::BilinearForm form(&space);form.AddDomainIntegrator(new mfem::ElasticityIntegrator(lambda,mu));form.Assemble();
    mfem::SparseMatrix A;mfem::Vector b,x;form.FormLinearSystem(essential,u,load,A,x,b);mfem::GSSmoother pre(A);mfem::CGSolver cg;cg.SetOperator(A);cg.SetPreconditioner(pre);cg.SetRelTol(1e-10);cg.SetAbsTol(0.0);cg.SetMaxIter(20000);cg.SetPrintLevel(0);cg.Mult(b,x);if(!cg.GetConverged())return 1;
    mfem::Vector residual(b.Size());A.Mult(x,residual);residual-=b;const double relative=residual.Norml2()/b.Norml2();form.RecoverFEMSolution(x,load,u);
    std::ofstream displacement(argv[2]);displacement<<std::setprecision(17);for(int n=0;n<nv;n++){space.GetVertexVDofs(n,vdofs);displacement<<u[vdofs[0]]<<" "<<u[vdofs[1]]<<" "<<u[vdofs[2]]<<"\n";}
    std::cout<<std::setprecision(17)<<"{\"fixture\":\"solidcraft_bracket_tetra_research_only\",\"applied_work_j\":"<<(load*u)<<",\"free_relative_residual\":"<<relative<<",\"iterations\":"<<cg.GetNumIterations()<<"}\n";return relative<=1e-8?0:1;
}
